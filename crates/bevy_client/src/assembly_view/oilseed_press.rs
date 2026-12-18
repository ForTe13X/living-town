//! Textured oilseed works projected from the signed parcel, rooms and stock.
use super::*;
use crate::Expedition;
use sandbox_world::oilseed::OilseedStatus;
use worldgen::regional::{GrainStation, OilseedPress, OilseedTile};

const INTAKE: &str = "kits/models/oilseed192-intake.glb";
const PRESS: &str = "kits/models/oilseed192-press.glb";
const MEAL: &str = "kits/models/oilseed192-meal-packout.glb";
const OIL: &str = "kits/models/oilseed192-oil-tank.glb";
const SACK: &str = "kits/models/oilseed192-meal-sack.glb";
const CAN: &str = "kits/models/oilseed192-crude-oil-can.glb";
const SIGN: &str = "kits/models/oilseed192-sign.glb";
const SOY: &str = "kits/models/oilseed192-soy-row.glb";
const TRUCK: &str = "kits/models/grain158-truck.glb";
const RIDGE_VENT: &str = "kits/models/feed159-exhaust.glb";
const PLINTH: f32 = 0.44;
const ENTRY_HEAD: f32 = 2.34;
const SACK_CONTACTS: &[Vec3] = &[
    Vec3::new(-0.139, 0.340, -0.118),
    Vec3::new(0.139, 0.340, -0.118),
];
const CAN_CONTACTS: &[Vec3] = &[Vec3::new(0., 0.280, -0.260)];

fn zone(room: RoomKind) -> Tint {
    color(
        match room {
            RoomKind::Service => [0.55, 0.54, 0.45],
            RoomKind::Workshop => [0.44, 0.49, 0.46],
            RoomKind::Storage => [0.58, 0.52, 0.43],
            _ => [0.52, 0.53, 0.49],
        },
        1.,
    )
}

pub(super) fn tile(
    geom: &mut ChunkGeometry,
    site: &OilseedPress,
    role: OilseedTile,
    point: Point,
    lod: Lod,
) -> bool {
    let base = ground(point) - ground(point.chunk().origin());
    let colour = color([0.55, 0.48, 0.33], 1.);
    match role {
        OilseedTile::Ground => return false,
        OilseedTile::Crop => {
            if lod != Lod::Far {
                geom.outdoor_imports.push(ImportedFixture {
                    path: SOY,
                    pose: Transform::from_translation(base + Vec3::Y * 0.006)
                        .with_rotation(Frame::new(site).rotation),
                });
            }
        }
        OilseedTile::Vehicle => {
            geom.ground_surfaces.with(Surface::FarmConcrete).horizontal(
                base + Vec3::Y * PAVEMENT_HEIGHT,
                Vec2::ONE,
                color([0.51, 0.50, 0.45], 1.),
            );
            if [site.receiving_truck, site.dispatch_truck].contains(&point) {
                let frame = Frame::new(site);
                for x in [-0.44, 0.44] {
                    geom.decor.surface_oriented_box(
                        base + frame.across * x + Vec3::Y * (PAVEMENT_HEIGHT + 0.004),
                        Vec3::new(0.06, 0.005, 0.98),
                        frame.rotation,
                        colour,
                        Surface::Siding,
                    );
                }
            }
        }
        OilseedTile::Staff => {
            geom.ground_surfaces.with(Surface::FarmConcrete).horizontal(
                base + Vec3::Y * PAVEMENT_HEIGHT,
                Vec2::ONE,
                color([0.59, 0.59, 0.54], 1.),
            );
        }
        OilseedTile::Room(room) | OilseedTile::Fixture(room) => {
            geom.ground_surfaces.with(Surface::ShopConcrete).horizontal(
                base + Vec3::Y * FLOOR,
                Vec2::ONE,
                zone(room),
            );
            if matches!(role, OilseedTile::Room(_)) {
                mark_aisle(&mut geom.decor, site, point, base);
            }
            if [
                site.raw.stand,
                site.press.stand,
                site.meal.stand,
                site.oil.stand,
            ]
            .contains(&point)
            {
                // The painted bars mark the actual operator contact on the aisle.
                for edge in [-0.37, 0.37] {
                    geom.decor.horizontal(
                        base + Vec3::new(0., FLOOR + 0.004, edge),
                        Vec2::new(0.79, 0.045),
                        colour,
                    );
                    geom.decor.horizontal(
                        base + Vec3::new(edge, FLOOR + 0.004, 0.),
                        Vec2::new(0.045, 0.69),
                        colour,
                    );
                }
            } else if matches!(role, OilseedTile::Fixture(_)) {
                let props = &site.building.props;
                for (x, z) in SIDES {
                    let next = Point::new(point.x + x, point.y + z);
                    if props.iter().any(|prop| prop.point == next) {
                        continue;
                    }
                    let x = x as f32;
                    let z = z as f32;
                    geom.decor.horizontal(
                        base + Vec3::new(x * 0.475, FLOOR + 0.003, z * 0.475),
                        Vec2::new(0.97 - x.abs() * 0.925, 0.97 - z.abs() * 0.925),
                        colour,
                    );
                }
            }
        }
        OilseedTile::Wall | OilseedTile::Door => {
            geom.ground_surfaces.with(Surface::ShopConcrete).horizontal(
                base + Vec3::Y * FLOOR,
                Vec2::ONE,
                zone(RoomKind::Circulation),
            );
        }
    }
    true
}

fn mark_aisle(mesh: &mut Batch, site: &OilseedPress, point: Point, base: Vec3) {
    let Some((path, tint)) = [
        (&site.receiving_route, [0.67, 0.56, 0.36]),
        (&site.dispatch_route, [0.61, 0.58, 0.47]),
        (&site.operating_route, [0.40, 0.55, 0.48]),
    ]
    .into_iter()
    .find(|(path, _)| path.contains(&point)) else {
        return;
    };
    let ink = color(tint, 1.);
    let at = base + Vec3::Y * (FLOOR + 0.002);
    mesh.horizontal(at, Vec2::splat(0.39), ink);
    for (dx, dz) in SIDES {
        let next = Point::new(point.x + dx, point.y + dz);
        if !path
            .windows(2)
            .any(|step| step == [point, next] || step == [next, point])
        {
            continue;
        }
        let x = dx as f32;
        let z = dz as f32;
        mesh.horizontal(
            at + Vec3::new(x * 0.3475, 0., z * 0.3475),
            Vec2::new(0.39 - x.abs() * 0.085, 0.39 - z.abs() * 0.085),
            ink,
        );
    }
}

#[derive(Clone, Copy)]
struct Frame {
    across: Vec3,
    inward: Vec3,
    rotation: Quat,
}

impl Frame {
    fn new(site: &OilseedPress) -> Self {
        let [x, z] = site.inward;
        Self {
            across: Vec3::new(z as f32, 0., -x as f32),
            inward: Vec3::new(x as f32, 0., z as f32),
            rotation: Quat::from_rotation_y((x as f32).atan2(z as f32)),
        }
    }

    fn half_width(self, site: &OilseedPress) -> f32 {
        (self.across.abs().dot(ground(site.max) - ground(site.min)) + 1.) * 0.5
    }

    fn eave_height(self, site: &OilseedPress, lateral: f32) -> f32 {
        f32::from(site.height) + (self.half_width(site) - lateral.abs()).max(0.) * 0.18
    }

    fn local_x(self, site: &OilseedPress, point: Point) -> f32 {
        self.across.dot(ground(point) - ground(site.id))
    }
}

fn roof_tile(roof: &mut Batch, frame: Frame, site: &OilseedPress, point: Point, base: Vec3) {
    let lateral = frame.local_x(site, point);
    let sections: &[(f32, f32)] = if lateral == 0. {
        &[(-0.5, 0.), (0., 0.5)]
    } else {
        &[(-0.5, 0.5)]
    };
    for &(left, right) in sections {
        let at = |x, z| {
            base + frame.across * x
                + frame.inward * z
                + Vec3::Y * frame.eave_height(site, lateral + x)
        };
        roof.face(
            [
                at(left, -0.5),
                at(left, 0.5),
                at(right, 0.5),
                at(right, -0.5),
            ],
            color([0.50, 0.38, 0.32], 1.),
        );
    }
}

struct WallFace {
    base: Vec3,
    normal: Vec3,
    lateral: f32,
    across: Vec3,
}

impl WallFace {
    fn at(&self, span: f32, y: f32) -> Vec3 {
        self.base + self.normal * 0.5 + Vec3::Y.cross(self.normal) * span + Vec3::Y * y
    }

    fn section(
        &self,
        batch: &mut Batch,
        start: f32,
        end: f32,
        low: f32,
        high: [f32; 2],
        tint: Tint,
    ) {
        // The tangent points along the exterior face with outward winding.
        batch.face(
            [
                self.at(start, low),
                self.at(end, low),
                self.at(end, high[1]),
                self.at(start, high[0]),
            ],
            tint,
        );
    }

    fn clad(
        &self,
        shell: &mut surfaces::SurfaceBatches,
        site: &OilseedPress,
        frame: Frame,
        low: f32,
        window: bool,
    ) {
        let span_axis = Vec3::Y.cross(self.normal);
        let ridge = |span| {
            frame.eave_height(
                site,
                self.lateral + self.across.dot(self.normal * 0.5 + span_axis * span),
            )
        };
        let top = [ridge(-0.5), ridge(0.5)];
        let siding = color([0.53, 0.63, 0.64], 1.);
        let sheet = shell.with(Surface::Sheet);
        if window {
            let bottom = 1.77;
            let head = 2.82;
            self.section(sheet, -0.5, 0.5, head, top, siding);
            self.section(sheet, -0.5, 0.5, low, [bottom; 2], siding);
            for (a, b) in [(-0.5, -0.37), (0.37, 0.5)] {
                self.section(sheet, a, b, bottom, [head; 2], siding);
            }
            let sash = shell.with(Surface::Glass);
            self.section(
                sash,
                -0.37,
                0.37,
                bottom,
                [head; 2],
                color([0.64, 0.72, 0.68], 1.),
            );
        } else if self.lateral == 0. && self.normal.dot(frame.inward).abs() > 0.5 {
            self.section(sheet, -0.5, 0., low, [top[0], ridge(0.)], siding);
            self.section(sheet, 0., 0.5, low, [ridge(0.), top[1]], siding);
        } else {
            self.section(sheet, -0.5, 0.5, low, top, siding);
        }
    }

    fn trim(&self, mesh: &mut Batch, window: bool) {
        let rotation = Quat::from_rotation_y(self.normal.x.atan2(self.normal.z));
        let frame = color([0.25, 0.31, 0.30], 1.);
        mesh.surface_oriented_box(
            self.at(0., PLINTH - 0.025),
            Vec3::new(1., 0.052, 0.050),
            rotation,
            frame,
            Surface::Sheet,
        );
        if !window {
            return;
        }
        for x in [-0.37, 0., 0.37] {
            mesh.surface_oriented_box(
                self.at(x, 2.295),
                Vec3::new(0.036, 1.07, 0.054),
                rotation,
                frame,
                Surface::Sheet,
            );
        }
        for (height, depth) in [(1.77, 0.13), (2.30, 0.041), (2.82, 0.058)] {
            mesh.surface_oriented_box(
                self.at(0., height),
                Vec3::new(0.80, 0.043, depth),
                rotation,
                frame,
                Surface::Sheet,
            );
        }
    }

    fn door(&self, mesh: &mut Batch, public: bool, open: bool, cutaway: bool) {
        let turn = Quat::from_rotation_y(self.normal.x.atan2(self.normal.z));
        let steel = color(
            if public {
                [0.23, 0.37, 0.32]
            } else {
                [0.36, 0.42, 0.42]
            },
            1.,
        );
        let dark = color([0.25, 0.30, 0.30], 1.);
        let tall = if cutaway { 0.25 } else { ENTRY_HEAD };
        for x in [-0.458, 0.458] {
            mesh.surface_oriented_box(
                self.at(x, tall * 0.5) - self.normal * 0.09,
                Vec3::new(0.084, tall, 0.18),
                turn,
                dark,
                Surface::Siding,
            );
        }
        mesh.surface_oriented_box(
            self.at(0., 0.011) - self.normal * 0.14,
            Vec3::new(0.84, 0.022, 0.36),
            turn,
            dark,
            Surface::Siding,
        );
        if !cutaway {
            mesh.surface_oriented_box(
                self.at(0., ENTRY_HEAD - 0.08) - self.normal * 0.09,
                Vec3::new(0.84, 0.16, 0.18),
                turn,
                dark,
                Surface::Siding,
            );
        }
        let hinge = self.base + self.normal * 0.44 - turn * Vec3::X * 0.405;
        let leaf = turn * Quat::from_rotation_y(if open { FRAC_PI_2 } else { 0. });
        let h = if cutaway { 0.17 } else { ENTRY_HEAD - 0.19 };
        mesh.surface_oriented_box(
            hinge + leaf * Vec3::new(0.405, h * 0.5 + 0.025, 0.),
            Vec3::new(0.81, h, 0.057),
            leaf,
            steel,
            Surface::Sheet,
        );
        if !cutaway {
            for z in [-1., 1.] {
                mesh.surface_oriented_box(
                    hinge + leaf * Vec3::new(0.70, 1.06, z * 0.045),
                    Vec3::new(0.096, 0.038, 0.047),
                    leaf,
                    dark,
                    Surface::Siding,
                );
                mesh.surface_oriented_box(
                    hinge + leaf * Vec3::new(0.405, 0.17, z * 0.031),
                    Vec3::new(0.746, 0.20, 0.011),
                    leaf,
                    color([0.63, 0.64, 0.56], 1.),
                    Surface::Siding,
                );
            }
        }
    }
}

pub(super) fn attach(
    site: &OilseedPress,
    world: &Sandbox,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    parent: (Entity, ChunkCoord),
    active: Option<Point>,
) {
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    let (root, coord) = parent;
    let origin = coord.origin();
    let offset = ground(origin);
    let frame = Frame::new(site);
    let outside = commands.spawn((Transform::IDENTITY, ChildOf(root))).id();
    mark_cutaway(commands, outside, site.id, false, active);
    let inside = commands.spawn((Transform::IDENTITY, ChildOf(root))).id();
    mark_cutaway(commands, inside, site.id, true, active);
    let mut shell = surfaces::SurfaceBatches::default();
    let mut trim = Batch::default();
    let mut cut = Batch::default();
    for &point in site.building.tiles.iter().filter(|p| p.chunk() == coord) {
        let base = ground(point) - offset + Vec3::Y * FLOOR;
        roof_tile(shell.with(Surface::Sheet), frame, site, point, base);
        let Some((_, role)) = region.oilseed_at(point) else {
            continue;
        };
        if !matches!(role, OilseedTile::Wall | OilseedTile::Door) {
            continue;
        }
        let mut exterior = false;
        for (x, z) in SIDES {
            if region
                .oilseed_at(Point::new(point.x + x, point.y + z))
                .is_some_and(|(s, r)| s.id == site.id && r.is_building())
            {
                continue;
            }
            exterior = true;
            let normal = Vec3::new(x as f32, 0., z as f32);
            let wall = WallFace {
                base,
                normal,
                lateral: frame.local_x(site, point),
                across: frame.across,
            };
            let door = role == OilseedTile::Door;
            let along = frame.inward.dot(ground(point) - ground(site.id)) as i32;
            let window = !door && normal.dot(frame.across).abs() > 0.5 && along.rem_euclid(4) == 2;
            wall.clad(
                &mut shell,
                site,
                frame,
                if door { ENTRY_HEAD } else { PLINTH },
                window,
            );
            if door {
                wall.door(&mut trim, point == site.id, world.door_open(point), false);
                wall.door(&mut cut, point == site.id, world.door_open(point), true);
            } else {
                wall.section(
                    shell.with(Surface::MillBrick),
                    -0.5,
                    0.5,
                    0.,
                    [PLINTH; 2],
                    color([0.60, 0.49, 0.39], 1.),
                );
                wall.trim(&mut trim, window);
            }
        }
        if role == OilseedTile::Wall {
            let h = if exterior { 0.34 } else { 0.82 };
            let wall = color(
                if exterior {
                    [0.57, 0.49, 0.40]
                } else {
                    [0.71, 0.68, 0.56]
                },
                1.,
            );
            let poche = color([0.17, 0.18, 0.20], 1.);
            let skirt = color([0.35, 0.43, 0.37], 1.);
            cut.surface_box(
                base + Vec3::Y * 0.02,
                Vec3::new(1., 0.04, 1.),
                color([0.50, 0.48, 0.43], 1.),
                Surface::Concrete,
            );
            if exterior {
                for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                    let adj = Point::new(point.x + dx, point.y + dz);
                    if !region
                        .oilseed_at(adj)
                        .is_some_and(|(other, t)| other.id == site.id && t.is_building())
                    {
                        let n = Vec3::new(dx as f32, 0., dz as f32);
                        let sz = Vec3::new(
                            if dx != 0 { 0.20 } else { 1.0 },
                            h,
                            if dz != 0 { 0.20 } else { 1.0 },
                        );
                        cut.surface_box(
                            base + n * 0.40 + Vec3::Y * (h * 0.5),
                            sz,
                            wall,
                            Surface::UpperLimewash,
                        );
                        cut.surface_box(
                            base + n * 0.40 + Vec3::Y * (h + 0.021),
                            Vec3::new(sz.x + 0.016, 0.042, sz.z + 0.016),
                            poche,
                            Surface::Concrete,
                        );
                    }
                }
            } else {
                cut.surface_box(
                    base + Vec3::Y * (h * 0.5),
                    Vec3::new(0.11, h, 0.11),
                    wall,
                    Surface::UpperLimewash,
                );
                cut.surface_box(
                    base + Vec3::Y * (h + 0.021),
                    Vec3::new(0.124, 0.042, 0.124),
                    poche,
                    Surface::Concrete,
                );
                for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                    let adj = Point::new(point.x + dx, point.y + dz);
                    if region.oilseed_at(adj).is_some_and(|(other, t)| {
                        other.id == site.id && matches!(t, OilseedTile::Wall | OilseedTile::Door)
                    }) {
                        let axis = Vec3::new(dx as f32, 0., dz as f32);
                        let arm_sz = Vec3::new(0.11, h, 0.11) + axis.abs() * 0.39;
                        cut.surface_box(
                            base + axis * 0.25 + Vec3::Y * (h * 0.5),
                            arm_sz,
                            wall,
                            Surface::UpperLimewash,
                        );
                        cut.surface_box(
                            base + axis * 0.25 + Vec3::Y * 0.052,
                            Vec3::new(arm_sz.x + 0.016, 0.105, arm_sz.z + 0.016),
                            skirt,
                            Surface::Siding,
                        );
                        cut.surface_box(
                            base + axis * 0.25 + Vec3::Y * (h + 0.021),
                            Vec3::new(arm_sz.x + 0.014, 0.042, arm_sz.z + 0.014),
                            poche,
                            Surface::Concrete,
                        );
                    }
                }
            }
        }
    }
    shell.spawn_with_fallback(commands, meshes, assets, outside, origin);
    trim.spawn(commands, meshes, assets, outside);
    cut.spawn(commands, meshes, assets, inside);
    let mut roofwork = Vec::new();
    if site.id.chunk() == coord {
        roofwork.push(ImportedFixture {
            path: SIGN,
            pose: Transform::from_translation(
                ground(site.id) - offset - frame.inward * 0.50 + Vec3::Y * (FLOOR + 2.82),
            )
            .with_rotation(frame.rotation),
        });
    }
    let equipment = if site.tier == worldgen::regional::OilseedTier::Expanded {
        &[site.raw.point, site.press.point][..]
    } else {
        &[site.press.point][..]
    };
    for &point in equipment.iter().filter(|point| point.chunk() == coord) {
        let lateral = frame.local_x(site, point);
        let normal = (Vec3::Y + frame.across * (lateral.signum() * 0.18)).normalize();
        roofwork.push(ImportedFixture {
            path: RIDGE_VENT,
            pose: Transform::from_translation(
                ground(point) - offset + Vec3::Y * (FLOOR + frame.eave_height(site, lateral)),
            )
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, normal) * frame.rotation),
        });
    }
    attach_imports(commands, outside, roofwork);
    machines(commands, site, frame, (inside, coord), offset);
}

fn station_pose(station: GrainStation, offset: Vec3) -> Transform {
    let stand = ground(station.stand) - ground(station.point);
    Transform::from_translation(ground(station.point) - offset + Vec3::Y * FLOOR)
        .with_rotation(Quat::from_rotation_y((-stand.x).atan2(-stand.z)))
}

fn machines(
    commands: &mut Commands,
    site: &OilseedPress,
    frame: Frame,
    parent: (Entity, ChunkCoord),
    offset: Vec3,
) {
    let (inside, coord) = parent;
    let mut imports = Vec::new();
    for (path, station) in [(INTAKE, site.raw), (MEAL, site.meal), (OIL, site.oil)] {
        if station.point.chunk() == coord {
            imports.push(ImportedFixture {
                path,
                pose: station_pose(station, offset),
            });
        }
    }
    if site.press.point.chunk() == coord {
        let base = ground(site.press.point) - offset + Vec3::Y * FLOOR - frame.inward * 0.5;
        imports.push(ImportedFixture {
            path: PRESS,
            pose: Transform::from_translation(base).with_rotation(frame.rotation),
        });
        commands.spawn((
            PressLamp(site.id),
            PointLight {
                color: Color::srgb(0.83, 0.65, 0.29),
                intensity: 0.,
                range: 1.7,
                ..default()
            },
            Transform::from_translation(base + frame.rotation * Vec3::new(1.413, 1.135, -0.380)),
            ChildOf(inside),
        ));
    }
    attach_imports(commands, inside, imports);
    for (station, path, contacts) in [
        (site.meal, SACK, SACK_CONTACTS),
        (site.oil, CAN, CAN_CONTACTS),
    ] {
        if station.point.chunk() != coord {
            continue;
        }
        let anchor = station_pose(station, offset);
        let id = site.id;
        commands.queue(move |world: &mut World| {
            let Some(server) = world.get_resource::<AssetServer>() else {
                return;
            };
            let model = server.load(GltfAssetLabel::Scene(0).from_asset(path));
            for (i, &contact) in contacts.iter().enumerate() {
                world.spawn((
                    Packout {
                        id,
                        minimum: i as u16 + 1,
                        oil: path == CAN,
                    },
                    WorldAssetRoot(model.clone()),
                    Transform::from_translation(anchor.transform_point(contact))
                        .with_rotation(anchor.rotation),
                    Visibility::Hidden,
                    ChildOf(inside),
                ));
            }
        });
    }
}

#[derive(Component)]
pub(crate) struct PressLamp(Point);

#[derive(Component)]
pub(crate) struct Packout {
    id: Point,
    minimum: u16,
    oil: bool,
}

#[derive(Component)]
pub(crate) struct MealHaul(Point);

pub(crate) fn sync(
    mut commands: Commands,
    exp: Res<Expedition>,
    server: Res<AssetServer>,
    mut lamps: Query<(&PressLamp, &mut PointLight)>,
    mut packs: Query<(&Packout, &mut Visibility)>,
    mut haul: Query<(Entity, &MealHaul, &mut Transform)>,
) {
    for (lamp, mut light) in &mut lamps {
        light.intensity = if exp
            .world
            .oilseed_status(lamp.0)
            .is_some_and(|status| status.batch.is_some())
        {
            8_400.
        } else {
            0.
        };
    }
    for (pack, mut visible) in &mut packs {
        let quantity = exp
            .world
            .oilseed_status(pack.id)
            .map_or(0, |s| if pack.oil { s.oil } else { s.meal });
        *visible = if quantity >= pack.minimum {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }

    let mut receiving = std::collections::BTreeMap::new();
    if let WorldSource::Region(region) = exp.world.worldgen() {
        let tick = exp.world.inhabitant_tick();
        for site in region.oilseed_presses() {
            let Some(OilseedStatus {
                delivery: Some(delivery),
                truck: Some(point),
                ..
            }) = exp.world.oilseed_status(site.id)
            else {
                continue;
            };
            if tick >= delivery.onsite
                || (ground(point) - ground(exp.world.player())).length_squared() > 100. * 100.
            {
                continue;
            }
            let start = site
                .truck_route
                .iter()
                .position(|p| *p == site.dispatch_truck)
                .unwrap_or_default();
            let route = site.truck_route[start..]
                .windows(2)
                .chain(site.delivery_route.windows(2));
            let heading = route
                .rev()
                .find(|edge| edge[0] == point || edge[1] == point)
                .map(|edge| (ground(edge[1]) - ground(edge[0])).normalize())
                .unwrap_or(Frame::new(site).inward);
            receiving.insert(
                site.id,
                Transform::from_translation(ground(point) - ground(exp.render_origin))
                    .with_rotation(Quat::from_rotation_y((-heading.x).atan2(-heading.z))),
            );
        }
    }
    for (entity, id, mut transform) in &mut haul {
        if let Some(pose) = receiving.remove(&id.0) {
            *transform = pose;
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (id, pose) in receiving {
        commands.spawn((
            MealHaul(id),
            WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(TRUCK))),
            pose,
            Visibility::Inherited,
        ));
    }
}
