//! Reclamation and casting yards projected from their measured parcel plans.
use super::*;
use crate::Expedition;
use sandbox_world::construction::{ConstructionCastPhase, ConstructionStatus};
use worldgen::regional::{
    ConstructionKind, ConstructionPair, ConstructionTile, ConstructionYard, GrainStation,
};

#[path = "construction_yard/ground_finish.rs"]
mod ground_finish;
#[path = "construction_yard/hall_finish.rs"]
mod hall_finish;
pub(super) use ground_finish::tile;

const BIN: &str = "kits/models/construction193-bin.glb";
const RUBBLE: &str = "kits/models/construction193-rubble.glb";
const GRADED: &str = "kits/models/construction193-graded.glb";
const FINES: &str = "kits/models/construction193-fines.glb";
const CRUSHER: &str = "kits/models/construction193-crusher.glb";
const MIXER: &str = "kits/models/construction193-mixer.glb";
const BINDER: &str = "kits/models/construction193-binder.glb";
const PALLET: &str = "kits/models/construction193-pallet.glb";
const KERB: &str = "kits/models/construction193-kerbs.glb";
const CURE_RACK: &str = "kits/models/construction193-cure-rack.glb";
const CURE_COVER: &str = "kits/models/construction193-cure-cover.glb";
const RECLAMATION_SIGN: &str = "kits/models/construction193-sign.glb";
const PRECAST_SIGN: &str = "kits/models/construction193-precast-sign.glb";
const HAULER: &str = "kits/models/grain158-truck.glb";
const DOOR_HEAD: f32 = 2.43;
const PLINTH: f32 = 0.88;

fn site_floor(yard: &ConstructionYard) -> f32 {
    if yard.building.is_some() {
        FLOOR
    } else {
        PAVEMENT_HEIGHT
    }
}

#[derive(Clone, Copy)]
struct Frame {
    across: Vec3,
    inward: Vec3,
    yaw: Quat,
}

impl Frame {
    fn new(yard: &ConstructionYard) -> Self {
        let [x, z] = yard.inward;
        let inward = Vec3::new(x as f32, 0., z as f32);
        Self {
            across: Vec3::new(inward.z, 0., -inward.x),
            inward,
            yaw: Quat::from_rotation_y(inward.x.atan2(inward.z)),
        }
    }

    fn roof_height(self, yard: &ConstructionYard, p: Vec3) -> f32 {
        let span = self.across.abs().dot(ground(yard.max) - ground(yard.min)) + 1.;
        f32::from(yard.height) + (self.across.dot(p - ground(yard.id)) + span * 0.5) * 0.095
    }
}

struct Face {
    center: Vec3,
    normal: Vec3,
}

impl Face {
    fn at(&self, x: f32, y: f32) -> Vec3 {
        self.center + self.normal * 0.50 + Vec3::Y.cross(self.normal) * x + Vec3::Y * y
    }

    fn panel(&self, mesh: &mut Batch, x: [f32; 2], bottom: f32, top: [f32; 2], tint: Tint) {
        mesh.face(
            [
                self.at(x[0], bottom),
                self.at(x[1], bottom),
                self.at(x[1], top[1]),
                self.at(x[0], top[0]),
            ],
            tint,
        );
    }

    fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.normal.x.atan2(self.normal.z))
    }

    fn cladding(
        &self,
        shell: &mut surfaces::SurfaceBatches,
        trim: &mut Batch,
        roof: [f32; 2],
        aperture: Aperture,
    ) {
        let zinc = color([0.66, 0.67, 0.61], 1.);
        let concrete = color([0.69, 0.63, 0.55], 1.);
        let frame = color([0.42, 0.29, 0.22], 1.);
        let span = [-0.5, 0.5];
        if aperture != Aperture::Door {
            self.panel(
                shell.with(Surface::WorksBlock),
                span,
                0.,
                [PLINTH; 2],
                concrete,
            );
        }
        if aperture == Aperture::Window {
            let glass = [-0.376, 0.376];
            let bottom = 1.78;
            let top = 3.04;
            let wall = shell.with(Surface::Sheet);
            self.panel(wall, span, PLINTH, [bottom; 2], zinc);
            self.panel(wall, span, top, roof, zinc);
            for side in [[-0.5, glass[0]], [glass[1], 0.5]] {
                self.panel(wall, side, bottom, [top; 2], zinc);
            }
            self.panel(
                shell.with(Surface::Glass),
                glass,
                bottom,
                [top; 2],
                color([0.62, 0.67, 0.65], 1.),
            );
            let turn = self.rotation();
            for x in [-0.376, 0., 0.376] {
                trim.surface_oriented_box(
                    self.at(x, 2.41),
                    Vec3::new(0.035, 1.28, 0.062),
                    turn,
                    frame,
                    Surface::Sheet,
                );
            }
            for (y, depth) in [(bottom, 0.12), (2.41, 0.058), (top, 0.058)] {
                trim.surface_oriented_box(
                    self.at(0., y),
                    Vec3::new(0.805, 0.044, depth),
                    turn,
                    frame,
                    Surface::Sheet,
                );
            }
        } else {
            let base = if aperture == Aperture::Door {
                DOOR_HEAD
            } else {
                PLINTH
            };
            self.panel(shell.with(Surface::Sheet), span, base, roof, zinc);
        }
        if aperture != Aperture::Door {
            trim.surface_oriented_box(
                self.at(0., PLINTH),
                Vec3::new(1., 0.055, 0.042),
                self.rotation(),
                frame,
                Surface::Sheet,
            );
        }
    }

    fn entry(&self, mesh: &mut Batch, open: bool, section: bool, staff: bool) {
        let height = if section { 0.32 } else { DOOR_HEAD };
        let turn = self.rotation();
        let frame = color([0.38, 0.27, 0.22], 1.);
        for x in [-0.459, 0.459] {
            mesh.surface_oriented_box(
                self.at(x, height * 0.5) - self.normal * 0.105,
                Vec3::new(0.082, height, 0.21),
                turn,
                frame,
                Surface::Sheet,
            );
        }
        mesh.surface_oriented_box(
            self.at(0., 0.009) - self.normal * 0.14,
            Vec3::new(0.83, 0.018, 0.35),
            turn,
            frame,
            Surface::Sheet,
        );
        if !section {
            mesh.surface_oriented_box(
                self.at(0., DOOR_HEAD - 0.055) - self.normal * 0.105,
                Vec3::new(0.84, 0.11, 0.21),
                turn,
                frame,
                Surface::Sheet,
            );
        }
        let hinge = self.center + turn * Vec3::new(-0.413, 0.016, 0.402);
        let leaf = turn * Quat::from_rotation_y(if open { FRAC_PI_2 } else { 0. });
        let height = if section { 0.28 } else { 2.29 };
        let skin = color(
            if staff {
                [0.38, 0.28, 0.23]
            } else {
                [0.54, 0.49, 0.44]
            },
            1.,
        );
        mesh.surface_oriented_box(
            hinge + leaf * Vec3::new(0.412, height * 0.5, 0.),
            Vec3::new(0.824, height, 0.049),
            leaf,
            skin,
            Surface::Concrete,
        );
        if !section {
            for side in [-1., 1.] {
                mesh.surface_oriented_box(
                    hinge + leaf * Vec3::new(0.412, 0.14, side * 0.028),
                    Vec3::new(0.76, 0.18, 0.011),
                    leaf,
                    color([0.72, 0.68, 0.58], 1.),
                    Surface::Concrete,
                );
                mesh.surface_oriented_box(
                    hinge + leaf * Vec3::new(0.72, 1.065, side * 0.042),
                    Vec3::new(0.109, 0.034, 0.055),
                    leaf,
                    frame,
                    Surface::Sheet,
                );
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Aperture {
    Door,
    Window,
    Solid,
}

pub(super) fn attach(
    yard: &ConstructionYard,
    world: &Sandbox,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    parent: (Entity, ChunkCoord),
    active: Option<Point>,
) {
    let (root, coord) = parent;
    let frame = Frame::new(yard);
    if let Some(building) = &yard.building {
        let exterior = commands.spawn((Transform::IDENTITY, ChildOf(root))).id();
        let interior = commands.spawn((Transform::IDENTITY, ChildOf(root))).id();
        mark_cutaway(commands, exterior, yard.id, false, active);
        mark_cutaway(commands, interior, yard.id, true, active);
        let bind = (yard, frame, world, coord);
        let (shell, trim, cutaway) = hall(bind, building);
        shell.spawn_with_fallback(commands, meshes, assets, exterior, coord.origin());
        trim.spawn(commands, meshes, assets, exterior);
        cutaway.spawn(commands, meshes, assets, interior);
        hall_finish::attach(yard, commands, meshes, assets, (interior, coord));
        if coord == yard.id.chunk() {
            attach_imports(
                commands,
                exterior,
                vec![ImportedFixture {
                    path: PRECAST_SIGN,
                    pose: Transform::from_translation(
                        ground(yard.id) - ground(coord.origin()) - frame.inward * 0.50
                            + Vec3::Y * (FLOOR + 3.02),
                    )
                    .with_rotation(frame.yaw),
                }],
            );
        }
        equipment(commands, meshes, assets, yard, frame, (interior, coord));
    } else {
        equipment(commands, meshes, assets, yard, frame, (root, coord));
    }
}

fn hall(
    (yard, frame, world, coord): (&ConstructionYard, Frame, &Sandbox, ChunkCoord),
    building: &BuildingPlan,
) -> (surfaces::SurfaceBatches, Batch, Batch) {
    let mut shell = surfaces::SurfaceBatches::default();
    let mut trim = Batch::default();
    let mut cut = Batch::default();
    let WorldSource::Region(region) = world.worldgen() else {
        return (shell, trim, cut);
    };
    let offset = ground(coord.origin());
    for &point in building.tiles.iter().filter(|p| p.chunk() == coord) {
        let world_pos = ground(point);
        let base = world_pos - offset + Vec3::Y * FLOOR;
        let roof = |p| frame.roof_height(yard, p);
        shell.with(Surface::Sheet).face(
            [(-0.5, -0.5), (-0.5, 0.5), (0.5, 0.5), (0.5, -0.5)].map(|(x, z)| {
                let delta = frame.across * x + frame.inward * z;
                base + delta + Vec3::Y * roof(world_pos + delta)
            }),
            color([0.58, 0.59, 0.55], 1.),
        );
        if point == yard.machine.point {
            extraction_stack(&mut trim, frame, yard, base, world_pos);
        }
        let Some((_, _, role)) = region.construction_at(point) else {
            continue;
        };
        if !matches!(role, ConstructionTile::Wall | ConstructionTile::Door) {
            continue;
        }
        let mut exterior = false;
        for (dx, dz) in SIDES {
            let adjacent = Point::new(point.x + dx, point.y + dz);
            if region
                .construction_at(adjacent)
                .is_some_and(|(_, neighbor, tile)| neighbor.id == yard.id && tile.is_building())
            {
                continue;
            }
            exterior = true;
            let normal = Vec3::new(dx as f32, 0., dz as f32);
            let face = Face {
                center: base,
                normal,
            };
            let tangent = Vec3::Y.cross(normal);
            let heights = [-0.5, 0.5].map(|x| roof(world_pos + normal * 0.50 + tangent * x));
            let row = frame.inward.dot(world_pos - ground(yard.id)) as i32;
            let aperture = if role == ConstructionTile::Door {
                Aperture::Door
            } else if normal.dot(frame.across).abs() > 0.5 && matches!(row.rem_euclid(6), 2 | 3) {
                Aperture::Window
            } else {
                Aperture::Solid
            };
            face.cladding(&mut shell, &mut trim, heights, aperture);
            if normal == -frame.across {
                let depth = frame.inward.dot(ground(yard.max) - ground(yard.min)).abs() as i32;
                low_eave(&mut trim, &face, heights[0], row == 0 || row == depth);
            }
            if aperture == Aperture::Door {
                face.entry(&mut trim, world.door_open(point), false, point == yard.id);
                face.entry(&mut cut, world.door_open(point), true, point == yard.id);
            }
        }
        if role == ConstructionTile::Wall {
            let height = if exterior { 0.34 } else { 0.78 };
            let wall_tint = color([0.65, 0.59, 0.49], 1.);
            let skirt_tint = color([0.43, 0.33, 0.27], 1.);
            let poche = color([0.17, 0.18, 0.20], 1.);
            cut.surface_box(
                base + Vec3::Y * 0.02,
                Vec3::new(1., 0.04, 1.),
                color([0.52, 0.49, 0.44], 1.),
                Surface::Concrete,
            );
            if exterior {
                for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                    let adjacent = Point::new(point.x + dx, point.y + dz);
                    if !region
                        .construction_at(adjacent)
                        .is_some_and(|(_, nb, t)| nb.id == yard.id && t.is_building())
                    {
                        let n = Vec3::new(dx as f32, 0., dz as f32);
                        let sz = Vec3::new(
                            if dx != 0 { 0.20 } else { 1.0 },
                            height,
                            if dz != 0 { 0.20 } else { 1.0 },
                        );
                        cut.surface_box(
                            base + n * 0.40 + Vec3::Y * (height * 0.5),
                            sz,
                            wall_tint,
                            Surface::Concrete,
                        );
                        cut.surface_box(
                            base + n * 0.40 + Vec3::Y * (height + 0.021),
                            Vec3::new(sz.x + 0.016, 0.042, sz.z + 0.016),
                            poche,
                            Surface::Concrete,
                        );
                    }
                }
            } else {
                cut.surface_box(
                    base + Vec3::Y * (height * 0.5),
                    Vec3::new(0.11, height, 0.11),
                    wall_tint,
                    Surface::Concrete,
                );
                cut.surface_box(
                    base + Vec3::Y * (height + 0.021),
                    Vec3::new(0.124, 0.042, 0.124),
                    poche,
                    Surface::Concrete,
                );
                for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                    let adjacent = Point::new(point.x + dx, point.y + dz);
                    if region.construction_at(adjacent).is_some_and(|(_, nb, t)| {
                        nb.id == yard.id
                            && matches!(t, ConstructionTile::Wall | ConstructionTile::Door)
                    }) {
                        let axis = Vec3::new(dx as f32, 0., dz as f32);
                        let arm_sz = Vec3::new(0.11, height, 0.11) + axis.abs() * 0.39;
                        cut.surface_box(
                            base + axis * 0.25 + Vec3::Y * (height * 0.5),
                            arm_sz,
                            wall_tint,
                            Surface::Concrete,
                        );
                        cut.surface_box(
                            base + axis * 0.25 + Vec3::Y * 0.052,
                            Vec3::new(arm_sz.x + 0.016, 0.105, arm_sz.z + 0.016),
                            skirt_tint,
                            Surface::Oak,
                        );
                        cut.surface_box(
                            base + axis * 0.25 + Vec3::Y * (height + 0.021),
                            Vec3::new(arm_sz.x + 0.014, 0.042, arm_sz.z + 0.014),
                            poche,
                            Surface::Concrete,
                        );
                    }
                }
            }
        }
    }
    (shell, trim, cut)
}

fn low_eave(mesh: &mut Batch, face: &Face, roof: f32, outlet: bool) {
    let zinc = color([0.65, 0.66, 0.60], 1.);
    let seam = color([0.39, 0.43, 0.42], 1.);
    let yaw = face.rotation();
    mesh.surface_oriented_box(
        face.at(0., roof - 0.089) + face.normal * 0.078,
        Vec3::new(1., 0.050, 0.151),
        yaw,
        seam,
        Surface::Concrete,
    );
    mesh.surface_oriented_box(
        face.at(0., roof - 0.048) + face.normal * 0.142,
        Vec3::new(1., 0.090, 0.045),
        yaw,
        zinc,
        Surface::Sheet,
    );
    if outlet {
        let pipe = face.normal * 0.061;
        mesh.surface_oriented_box(
            face.at(0., (roof + 0.12) * 0.5) + pipe,
            Vec3::new(0.089, roof - 0.31, 0.088),
            yaw,
            zinc,
            Surface::Sheet,
        );
        for y in [0.79, roof - 0.62] {
            mesh.surface_oriented_box(
                face.at(0., y) + pipe,
                Vec3::new(0.113, 0.052, 0.102),
                yaw,
                seam,
                Surface::Concrete,
            );
        }
        mesh.surface_oriented_box(
            face.at(0., 0.22) + face.normal * 0.133,
            Vec3::new(0.09, 0.093, 0.225),
            yaw,
            zinc,
            Surface::Sheet,
        );
    }
}

fn extraction_stack(
    mesh: &mut Batch,
    frame: Frame,
    yard: &ConstructionYard,
    base: Vec3,
    anchor: Vec3,
) {
    let height = frame.roof_height(yard, anchor);
    let edge = [(-0.52, -0.35), (-0.52, 0.35), (0.52, 0.35), (0.52, -0.35)];
    let curb = edge.map(|(x, z)| {
        let delta = frame.across * x + frame.inward * z;
        base + delta + Vec3::Y * (frame.roof_height(yard, anchor + delta) - 0.012)
    });
    let top = curb.map(|p| p.with_y(base.y + height + 0.165));
    let steel = color([0.50, 0.57, 0.56], 1.);
    mesh.prism(curb, top, steel);
    let support = base + Vec3::Y * (height + 0.162);
    mesh.surface_oriented_box(
        support + Vec3::Y * 0.127,
        Vec3::new(0.89, 0.26, 0.58),
        frame.yaw,
        color([0.24, 0.30, 0.32], 1.),
        Surface::Concrete,
    );
    for y in [0.045, 0.106, 0.167, 0.228] {
        for end in [-0.301, 0.301] {
            mesh.surface_oriented_box(
                support + frame.inward * end + Vec3::Y * y,
                Vec3::new(0.87, 0.031, 0.058),
                frame.yaw,
                steel,
                Surface::Sheet,
            );
        }
    }
    mesh.surface_oriented_box(
        support + Vec3::Y * 0.286,
        Vec3::new(1.02, 0.074, 0.72),
        frame.yaw,
        color([0.66, 0.68, 0.62], 1.),
        Surface::Concrete,
    );
}

fn station_pose(yard: &ConstructionYard, work: GrainStation, coord: ChunkCoord) -> Transform {
    let toward = ground(work.stand) - ground(work.point);
    Transform::from_translation(
        ground(work.point) - ground(coord.origin()) + Vec3::Y * site_floor(yard),
    )
    .with_rotation(Quat::from_rotation_y((-toward.x).atan2(-toward.z)))
}

fn equipment(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    yard: &ConstructionYard,
    frame: Frame,
    parent: (Entity, ChunkCoord),
) {
    let (root, coord) = parent;
    let reclaimed = yard.kind == ConstructionKind::Reclamation;
    let specs = if reclaimed {
        [
            (yard.intake, BIN),
            (yard.output, BIN),
            (yard.auxiliary, BIN),
        ]
    } else {
        [
            (yard.intake, BIN),
            (yard.output, PALLET),
            (yard.auxiliary, BINDER),
        ]
    };
    let mut fitted: Vec<_> = specs
        .into_iter()
        .filter(|(work, _)| work.point.chunk() == coord)
        .map(|(work, path)| ImportedFixture {
            path,
            pose: station_pose(yard, work, coord),
        })
        .collect();
    if yard.machine.point.chunk() == coord {
        let base = ground(yard.machine.point) - ground(coord.origin()) + Vec3::Y * site_floor(yard)
            - frame.inward * 0.5;
        fitted.push(ImportedFixture {
            path: if reclaimed { CRUSHER } else { MIXER },
            pose: Transform::from_translation(base).with_rotation(frame.yaw),
        });
        commands.spawn((
            MachineLight {
                id: yard.id,
                reclaimed,
            },
            PointLight {
                color: Color::srgb(0.92, 0.70, 0.28),
                intensity: 0.,
                range: 1.65,
                ..default()
            },
            Transform::from_translation(base + frame.yaw * Vec3::new(1.405, 1.15, -0.58)),
            ChildOf(root),
        ));
    }
    if reclaimed && coord == yard.intake.point.chunk() {
        let pose = station_pose(yard, yard.intake, coord);
        let mut posts = Batch::default();
        for x in [-0.354, 0.354] {
            posts.surface_oriented_box(
                pose.transform_point(Vec3::new(x, 0.615, 0.383)),
                Vec3::new(0.055, 1.23, 0.057),
                pose.rotation,
                color([0.31, 0.36, 0.34], 1.),
                Surface::Concrete,
            );
        }
        posts.spawn(commands, meshes, assets, root);
        fitted.push(ImportedFixture {
            path: RECLAMATION_SIGN,
            pose: Transform::from_translation(pose.transform_point(Vec3::new(0., 1.05, 0.348)))
                .with_rotation(pose.rotation)
                .with_scale(Vec3::splat(0.48)),
        });
    }
    let fill_at = Vec3::new(0., 0.085, 0.025);
    if reclaimed {
        for (work, path, role) in [
            (yard.intake, RUBBLE, MaterialRole::Rubble),
            (yard.output, GRADED, MaterialRole::Graded),
            (yard.auxiliary, FINES, MaterialRole::Fines),
        ] {
            stock(commands, parent, yard, work, path, fill_at, role);
        }
    } else {
        stock(
            commands,
            parent,
            yard,
            yard.intake,
            GRADED,
            fill_at,
            MaterialRole::Intake,
        );
        for (x, minimum) in [(-0.118, 1), (0.118, 2)] {
            stock(
                commands,
                parent,
                yard,
                yard.output,
                KERB,
                Vec3::new(x, 0.145, 0.),
                MaterialRole::Pallet(minimum),
            );
        }
        if let Some(cure) = yard.curing.filter(|work| work.point.chunk() == coord) {
            fitted.push(ImportedFixture {
                path: CURE_RACK,
                pose: station_pose(yard, cure, coord),
            });
            stock(
                commands,
                parent,
                yard,
                cure,
                CURE_COVER,
                Vec3::new(0., 0.390, 0.),
                MaterialRole::Cover,
            );
            for x in [-0.118, 0.118] {
                stock(
                    commands,
                    parent,
                    yard,
                    cure,
                    KERB,
                    Vec3::new(x, 0.390, 0.),
                    MaterialRole::CuredForm,
                );
            }
        }
    }
    attach_imports(commands, root, fitted);
}

#[derive(Clone, Copy)]
enum MaterialRole {
    Rubble,
    Graded,
    Fines,
    Intake,
    Pallet(u16),
    Cover,
    CuredForm,
}

#[derive(Component)]
pub(crate) struct YardStock {
    id: Point,
    role: MaterialRole,
    capacity: u16,
}

#[derive(Component)]
pub(crate) struct MachineLight {
    id: Point,
    reclaimed: bool,
}

#[derive(Component)]
pub(crate) struct AggregateTruck(Point);

fn stock(
    commands: &mut Commands,
    (root, coord): (Entity, ChunkCoord),
    yard: &ConstructionYard,
    work: GrainStation,
    path: &'static str,
    contact: Vec3,
    role: MaterialRole,
) {
    if work.point.chunk() != coord {
        return;
    }
    let support = station_pose(yard, work, coord);
    let pose = Transform::from_translation(support.transform_point(contact))
        .with_rotation(support.rotation);
    let stock = YardStock {
        id: yard.id,
        role,
        capacity: work.capacity,
    };
    commands.queue(move |world: &mut World| {
        let Some(server) = world.get_resource::<AssetServer>() else {
            return;
        };
        let model = server.load(GltfAssetLabel::Scene(0).from_asset(path));
        world.spawn((
            stock,
            WorldAssetRoot(model),
            pose,
            Visibility::Hidden,
            ChildOf(root),
        ));
    });
}

impl YardStock {
    fn visible_count(&self, status: ConstructionStatus) -> (bool, f32) {
        let units = match self.role {
            MaterialRole::Rubble => status.rubble,
            MaterialRole::Graded => status.graded_aggregate,
            MaterialRole::Fines => status.fines,
            MaterialRole::Intake => status.aggregate,
            MaterialRole::Pallet(minimum) => return (status.kerbs >= minimum, 1.),
            MaterialRole::Cover => {
                return (status.cast_phase == Some(ConstructionCastPhase::Curing), 1.);
            }
            MaterialRole::CuredForm => {
                return (status.cast_phase == Some(ConstructionCastPhase::Ready), 1.);
            }
        };
        (
            units > 0,
            0.40 + 0.60 * f32::from(units) / f32::from(self.capacity.max(1)),
        )
    }
}

pub(crate) fn sync(
    mut commands: Commands,
    exp: Res<Expedition>,
    server: Res<AssetServer>,
    mut switches: Query<(&MachineLight, &mut PointLight)>,
    mut materials: Query<(&YardStock, &mut Visibility, &mut Transform)>,
    mut trucks: Query<(Entity, &AggregateTruck, &mut Transform), Without<YardStock>>,
) {
    for (light, mut value) in &mut switches {
        let running = exp
            .world
            .construction_status(light.id)
            .is_some_and(|status| {
                if light.reclaimed {
                    status.crush.is_some()
                } else {
                    status.cast_phase == Some(ConstructionCastPhase::Mixing)
                }
            });
        value.intensity = if running { 9_800. } else { 0. };
    }
    for (stock, mut visible, mut pose) in &mut materials {
        let (show, height) = exp
            .world
            .construction_status(stock.id)
            .map_or((false, 1.), |p| stock.visible_count(p));
        *visible = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        pose.scale.y = height;
    }
    let mut poses = std::collections::BTreeMap::new();
    if let WorldSource::Region(region) = exp.world.worldgen() {
        for pair in region.construction_pairs() {
            let id = pair.reclamation.id;
            let Some(status) = exp.world.construction_status(id) else {
                continue;
            };
            let Some(point) = status.truck else {
                continue;
            };
            if ground(point).distance_squared(ground(exp.world.player())) > 100. * 100. {
                continue;
            }
            let (at, forward) = truck_motion(
                pair,
                status,
                point,
                exp.render_origin,
                exp.world.inhabitant_tick(),
                exp.world.tick_fraction(),
            );
            poses.insert(
                id,
                Transform::from_translation(at)
                    .with_rotation(Quat::from_rotation_y((-forward.x).atan2(-forward.z))),
            );
        }
    }
    for (entity, truck, mut pose) in &mut trucks {
        if let Some(target) = poses.remove(&truck.0) {
            *pose = target;
        } else {
            commands.entity(entity).despawn();
        }
    }
    if !poses.is_empty() {
        let model = server.load(GltfAssetLabel::Scene(0).from_asset(HAULER));
        for (site, pose) in poses {
            commands.spawn((
                AggregateTruck(site),
                WorldAssetRoot(model.clone()),
                pose,
                Visibility::Inherited,
            ));
        }
    }
}

fn truck_motion(
    pair: &ConstructionPair,
    status: ConstructionStatus,
    at: Point,
    render_origin: Point,
    tick: u64,
    fraction: f32,
) -> (Vec3, Vec3) {
    let source = &pair.reclamation;
    let receiver = &pair.precast;
    let receiver_dock = receiver
        .truck_route
        .iter()
        .position(|&p| p == receiver.dock)
        .unwrap_or_default();
    if status.returning {
        sampled_lane(
            receiver.truck_route[receiver_dock..].iter().copied(),
            at,
            render_origin,
            fraction,
        )
    } else if let Some(shipment) = status.shipment.filter(|shipment| tick < shipment.onsite) {
        let source_dock = source
            .truck_route
            .iter()
            .position(|&p| p == source.dock)
            .unwrap_or_default();
        let path = source.truck_route[source_dock..]
            .iter()
            .chain(pair.haul_route.iter().skip(1))
            .copied();
        let fraction = if tick.saturating_sub(shipment.departed) < 2 {
            0.
        } else {
            fraction
        };
        sampled_lane(path, at, render_origin, fraction)
    } else {
        sampled_lane(
            receiver.truck_route[..=receiver_dock].iter().copied(),
            at,
            render_origin,
            fraction,
        )
    }
}

pub(super) fn sampled_lane(
    mut path: impl Iterator<Item = Point>,
    point: Point,
    render_origin: Point,
    fraction: f32,
) -> (Vec3, Vec3) {
    let relative = |p: Point| {
        Vec3::new(
            (p.x - render_origin.x) as f32,
            0.0,
            (p.y - render_origin.y) as f32,
        )
    };
    let delta_vec =
        |from: Point, to: Point| Vec3::new((to.x - from.x) as f32, 0.0, (to.y - from.y) as f32);
    let mut before = point;
    while let Some(current) = path.next() {
        if current == point {
            let next = path.next().unwrap_or(point);
            let next_after = path.next().unwrap_or(next);
            let elapsed = fraction * 2.;
            let (from, to, t) = if elapsed < 1. {
                (point, next, elapsed)
            } else {
                (next, next_after, elapsed - 1.)
            };
            let movement = delta_vec(from, to);
            let heading = if movement.length_squared() > 0.1 {
                movement
            } else if next != point {
                delta_vec(point, next)
            } else {
                delta_vec(before, point)
            };
            return (
                relative(from) + movement * t,
                heading.try_normalize().unwrap_or(Vec3::NEG_Z),
            );
        }
        before = current;
    }
    (relative(point), Vec3::NEG_Z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampled_lane_subtracts_render_origin_in_i32_for_sub_mm_precision_at_large_coords() {
        let origin = Point::new(-250_000, -200_000);
        let route = [
            Point::new(-249_990, -199_992),
            Point::new(-249_989, -199_992),
            Point::new(-249_989, -199_991),
        ];
        // fraction = 0.005 -> elapsed = 0.01 along X from (-249_990) to (-249_989)
        let (pos, heading) = sampled_lane(route.into_iter(), route[0], origin, 0.005);
        assert!(
            (pos.x - 10.01).abs() < 1e-4,
            "expected sub-mm precision 10.01, got {}",
            pos.x
        );
        assert!((pos.z - 8.0).abs() < 1e-4);
        assert!(heading.abs_diff_eq(Vec3::X, 1e-5));

        // Verify smooth sub-mm increments across fraction steps
        let (pos_a, _) = sampled_lane(route.into_iter(), route[0], origin, 0.125);
        let (pos_b, _) = sampled_lane(route.into_iter(), route[0], origin, 0.1255);
        let step = pos_b.x - pos_a.x;
        assert!(
            (step - 0.001).abs() < 1e-5,
            "expected smooth 1mm step, got {step}"
        );
    }
}
