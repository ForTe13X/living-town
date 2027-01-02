//! Barn shells, working gates, and hog poses on the ordinary livestock plan.
use super::{Surface, cladding::Cladding, *};
use crate::{Expedition, footfall_audio::WildlifeSource};
use sandbox_world::{
    fauna::{AnimalActivity, AnimalSpecies},
    stock::{LivestockActivity, PastureSpecies},
};
use std::collections::BTreeMap;
use std::f32::consts::TAU;
use worldgen::regional::{GrainStation, LivestockFarm, LivestockTile};

const FINISHES: &str = "kits/models/livestock160-barn-finishes.glb";
const HOGS: [&str; 2] = [
    "kits/models/livestock160-hog-rose.glb",
    "kits/models/livestock160-hog-belt.glb",
];
const HOPPER: &str = "kits/models/livestock160-bulk-hopper.glb";
const FEEDER: &str = "kits/models/livestock160-pen-feeder.glb";
const DRINKER: &str = "kits/models/livestock160-pen-drinker.glb";
const AUGER: &str = "kits/models/livestock160-auger.glb";
const TRUCK: &str = "kits/models/grain158-truck.glb";

fn across(farm: &LivestockFarm) -> Vec3 {
    Vec3::new(
        farm.inward[1].unsigned_abs() as f32,
        0.,
        farm.inward[0].unsigned_abs() as f32,
    )
}

fn depth(farm: &LivestockFarm) -> Vec3 {
    Vec3::new(farm.inward[0] as f32, 0., farm.inward[1] as f32)
}

fn encloses(farm: &LivestockFarm, p: Point) -> bool {
    let v = farm.volume;
    (v.min.x..=v.max.x).contains(&p.x) && (v.min.y..=v.max.y).contains(&p.y)
}

fn roof_y(farm: &LivestockFarm, at: Vec3) -> f32 {
    let a = across(farm);
    let lo = a.dot(ground(farm.volume.min)) - 0.5;
    let hi = a.dot(ground(farm.volume.max)) + 0.5;
    let reach = (a.dot(at) - lo).min(hi - a.dot(at)).max(0.);
    FLOOR + f32::from(farm.volume.height) + 0.29 * reach
}

pub(super) fn tile(
    geom: &mut ChunkGeometry,
    farm: &LivestockFarm,
    role: LivestockTile,
    p: Point,
    seed: u64,
) {
    let base = ground(p) - ground(p.chunk().origin());
    if role == LivestockTile::Vehicle {
        if p == farm.feed_truck || farm.handling.as_ref().is_some_and(|bay| bay.truck == p) {
            let a = across(farm);
            let size = Vec2::new(0.115 + a.x * 1.9, 0.115 + a.z * 1.9);
            for edge in [-0.39, 0.39] {
                geom.decor.horizontal(
                    base + depth(farm) * edge + Vec3::Y * 0.020,
                    size,
                    color([0.74, 0.64, 0.33], 1.),
                );
            }
        }
        return;
    }
    if role == LivestockTile::Staff {
        geom.decor.horizontal(
            base + Vec3::Y * (PAVEMENT_HEIGHT + 0.006),
            Vec2::splat(0.69),
            color([0.58, 0.50, 0.28], 1.),
        );
        return;
    }
    if !role.is_building() {
        return;
    }
    let slats = farm.pens.iter().any(|pen| pen.slatted_cells.contains(&p));
    let rgb = if slats {
        [0.43, 0.445, 0.435]
    } else if matches!(role, LivestockTile::Room(RoomKind::Circulation)) {
        [0.55, 0.515, 0.46]
    } else {
        [0.55, 0.54, 0.495]
    };
    let floor = if geom.habitat_trees {
        geom.ground_surfaces.with(Surface::Concrete)
    } else {
        &mut geom.ground
    };
    let tint = color(rgb, 0.96 + 0.07 * unit(visual_sample(seed, p)));
    floor.horizontal(base + Vec3::Y * FLOOR, Vec2::ONE, tint);
    if slats {
        let forward = depth(farm);
        let size = Vec2::new(
            0.034 + 0.936 * forward.z.abs(),
            0.034 + 0.936 * forward.x.abs(),
        );
        for at in [-0.375, -0.125, 0.125, 0.375] {
            geom.decor.horizontal(
                base + forward * at + Vec3::Y * (FLOOR + 0.004),
                size,
                color([0.21, 0.215, 0.206], 1.),
            );
        }
    }
}

fn roof_tile(roof: &mut Cladding, farm: &LivestockFarm, p: Point, origin: Vec3) {
    let cross = across(farm);
    let along = cross.cross(Vec3::Y);
    let center = ground(p);
    let ridge = cross.dot((ground(farm.volume.min) + ground(farm.volume.max)) * 0.5 - center);
    let steps = [-0.5, ridge.clamp(-0.5, 0.5), 0.5];
    for [a, b] in [[steps[0], steps[1]], [steps[1], steps[2]]] {
        if b - a < 0.001 {
            continue;
        }
        let lo = center + cross * a;
        let hi = center + cross * b;
        let corners = [
            lo - along * 0.5,
            lo + along * 0.5,
            hi + along * 0.5,
            hi - along * 0.5,
        ];
        roof.quad(
            corners.map(|v| v - origin + Vec3::Y * roof_y(farm, v)),
            corners.map(|v| {
                let d = v - ground(farm.id);
                [cross.dot(d), along.dot(d)]
            }),
        );
    }
}

fn skin_tile(
    skin: &mut Cladding,
    trim: &mut Batch,
    farm: &LivestockFarm,
    p: Point,
    base: Vec3,
    door: bool,
) {
    let plinth = color([0.53, 0.48, 0.38], 1.);
    let offset = ground(p) - base + Vec3::Y * FLOOR;
    for (dx, dz) in SIDES {
        if encloses(farm, Point::new(p.x + dx, p.y + dz)) {
            continue;
        }
        let normal = Vec3::new(dx as f32, 0., dz as f32);
        let tangent = Vec3::Y.cross(normal);
        let center = ground(p) + normal * 0.5;
        let mid =
            across(farm).dot(center - (ground(farm.volume.min) + ground(farm.volume.max)) * 0.5);
        let split = if normal.dot(depth(farm)).abs() > 0.5 && mid.abs() < 0.01 {
            0.
        } else {
            -0.5
        };
        for [a, b] in [[-0.5, split], [split, 0.5]] {
            if b - a < 0.001 {
                continue;
            }
            let lo = center + tangent * a;
            let hi = center + tangent * b;
            let h0 = roof_y(farm, lo);
            let h1 = roof_y(farm, hi);
            let floor = FLOOR + if door { 2.30 } else { 0.48 };
            let u = tangent.dot(center - ground(farm.id));
            skin.quad(
                [
                    lo - offset + Vec3::Y * floor,
                    hi - offset + Vec3::Y * floor,
                    hi - offset + Vec3::Y * h1,
                    lo - offset + Vec3::Y * h0,
                ],
                [[u + a, floor], [u + b, floor], [u + b, h1], [u + a, h0]],
            );
        }
        if door {
            continue;
        }
        trim.surface_box(
            base + normal * 0.465 + Vec3::Y * 0.239,
            (Vec3::ONE - normal.abs()) * Vec3::new(1., 0.48, 1.) + normal.abs() * 0.083,
            plinth,
            Surface::TowerDressedStone,
        );
        let local = p.x.abs_diff(farm.id.x) + p.y.abs_diff(farm.id.y);
        if normal.dot(depth(farm)).abs() < 0.5 && local % 7 == 3 {
            let at = base + normal * 0.51 + Vec3::Y * (f32::from(farm.volume.height) - 0.78);
            let turn = Quat::from_rotation_arc(Vec3::Z, normal);
            trim.surface_oriented_box(
                at,
                Vec3::new(0.76, 0.61, 0.09),
                turn,
                color([0.345, 0.335, 0.30], 1.),
                Surface::Siding,
            );
            for slot in -2..=2 {
                trim.surface_oriented_box(
                    at + normal * 0.065 + Vec3::Y * slot as f32 * 0.091,
                    Vec3::new(0.62, 0.027, 0.08),
                    turn,
                    color([0.52, 0.51, 0.46], 1.),
                    Surface::Siding,
                );
            }
        }
    }
}

fn rail(batch: &mut Batch, center: Vec3, tangent: Vec3, length: f32, gate: bool) {
    let color_value = if gate {
        [0.28, 0.39, 0.36]
    } else {
        [0.46, 0.49, 0.47]
    };
    let span = Vec3::splat(0.036) + tangent.abs() * (length - 0.036);
    for y in [0.24, 0.48, 0.72, 0.91] {
        batch.surface_box(
            center + Vec3::Y * y,
            span,
            color(color_value, 1.),
            Surface::Siding,
        );
    }
    for reach in [-0.43, 0.43] {
        batch.surface_box(
            center + tangent * reach * length + Vec3::Y * 0.46,
            Vec3::new(0.062, 0.92, 0.062),
            color(color_value, 0.86),
            Surface::Siding,
        );
    }
}

fn gate(batch: &mut Batch, farm: &LivestockFarm, p: Point, at: Vec3, open: bool) {
    let pen = farm.pens.iter().find(|pen| pen.gate == p);
    let tangent = if pen.is_some() {
        depth(farm)
    } else {
        across(farm)
    };
    let inner = pen.map_or(depth(farm), |r| {
        (ground(r.gate) - ground(r.aisle)).normalize()
    });
    let hinge = at - tangent * 0.433;
    batch.surface_box(
        hinge + Vec3::Y * 0.51,
        Vec3::new(0.083, 1.02, 0.083),
        color([0.41, 0.45, 0.42], 1.),
        Surface::Siding,
    );
    if open {
        rail(batch, hinge + inner * 0.38, inner, 0.79, true);
    } else {
        rail(batch, at, tangent, 0.906, true);
    }
}

fn door(batch: &mut Batch, farm: &LivestockFarm, p: Point, base: Vec3, open: bool) {
    let outward = SIDES
        .into_iter()
        .find_map(|(dx, dz)| {
            (!encloses(farm, Point::new(p.x + dx, p.y + dz)))
                .then_some(Vec3::new(dx as f32, 0., dz as f32))
        })
        .unwrap_or_else(|| -depth(farm));
    let turn = Quat::from_rotation_arc(Vec3::Z, outward);
    let span = Vec3::Y.cross(outward);
    let edge = base + outward * 0.48;
    let frame = color([0.51, 0.49, 0.41], 1.);
    let tint = if p == farm.id {
        [0.28, 0.37, 0.31]
    } else {
        [0.43, 0.38, 0.31]
    };
    for side in [-1., 1.] {
        batch.surface_oriented_box(
            edge + span * 0.465 * side + Vec3::Y * 1.14,
            Vec3::new(0.067, 2.28, 0.105),
            turn,
            frame,
            Surface::Sheet,
        );
    }
    batch.surface_oriented_box(
        edge + Vec3::Y * 2.27,
        Vec3::new(1., 0.065, 0.101),
        turn,
        frame,
        Surface::Sheet,
    );
    if !open {
        batch.surface_oriented_box(
            edge + Vec3::Y * 1.12,
            Vec3::new(0.87, 2.24, 0.052),
            turn,
            color(tint, 1.),
            Surface::Siding,
        );
    }
}

fn fixture(point: GrainStation, origin: Vec3, path: &'static str) -> ImportedFixture {
    ImportedFixture {
        path,
        pose: Transform::from_translation(ground(point.point) - origin + Vec3::Y * FLOOR)
            .with_rotation(face(point.facing)),
    }
}

fn face(facing: u8) -> Quat {
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing))
}

pub(super) fn attach(
    farm: &LivestockFarm,
    world: &Sandbox,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    (root, coord): (Entity, ChunkCoord),
    active: Option<Point>,
) {
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    let origin = ground(coord.origin());
    let exterior = commands.spawn((Transform::IDENTITY, ChildOf(root))).id();
    let interior = commands.spawn((Transform::IDENTITY, ChildOf(root))).id();
    mark_cutaway(commands, exterior, farm.id, false, active);
    mark_cutaway(commands, interior, farm.id, true, active);
    let mut siding = Cladding::default();
    let mut roof = Cladding::default();
    let mut outside = Batch::default();
    let mut low = Batch::default();
    let mut fittings = Vec::new();
    for &p in farm.building.tiles.iter().filter(|p| p.chunk() == coord) {
        roof_tile(&mut roof, farm, p, origin);
        let base = ground(p) - origin + Vec3::Y * FLOOR;
        match region.livestock_farm_at(p).map(|(_, r)| r) {
            Some(LivestockTile::Wall) => {
                skin_tile(&mut siding, &mut outside, farm, p, base, false);
                let wall_tint = color([0.52, 0.49, 0.42], 1.);
                let poche = color([0.17, 0.18, 0.20], 1.);
                low.surface_box(
                    base + Vec3::Y * 0.02,
                    Vec3::new(1., 0.04, 1.),
                    color([0.46, 0.44, 0.39], 1.),
                    Surface::FarmConcrete,
                );
                let mut any_outer = false;
                for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                    let adj = Point::new(p.x + dx, p.y + dz);
                    if !farm.building.tiles.contains(&adj) {
                        any_outer = true;
                        let n = Vec3::new(dx as f32, 0., dz as f32);
                        let sz = Vec3::new(
                            if dx != 0 { 0.20 } else { 1.0 },
                            0.34,
                            if dz != 0 { 0.20 } else { 1.0 },
                        );
                        low.surface_box(
                            base + n * 0.40 + Vec3::Y * 0.17,
                            sz,
                            wall_tint,
                            Surface::Siding,
                        );
                        low.surface_box(
                            base + n * 0.40 + Vec3::Y * 0.358,
                            Vec3::new(sz.x + 0.016, 0.036, sz.z + 0.016),
                            poche,
                            Surface::Concrete,
                        );
                    } else if matches!(
                        region.livestock_farm_at(adj).map(|(_, r)| r),
                        Some(LivestockTile::Wall | LivestockTile::Door | LivestockTile::Gate)
                    ) {
                        let axis = Vec3::new(dx as f32, 0., dz as f32);
                        let arm_sz = Vec3::new(0.11, 0.34, 0.11) + axis.abs() * 0.39;
                        low.surface_box(
                            base + axis * 0.25 + Vec3::Y * 0.17,
                            arm_sz,
                            wall_tint,
                            Surface::Siding,
                        );
                        low.surface_box(
                            base + axis * 0.25 + Vec3::Y * 0.358,
                            Vec3::new(arm_sz.x + 0.014, 0.036, arm_sz.z + 0.014),
                            poche,
                            Surface::Concrete,
                        );
                    }
                }
                if !any_outer {
                    low.surface_box(
                        base + Vec3::Y * 0.17,
                        Vec3::new(0.11, 0.34, 0.11),
                        wall_tint,
                        Surface::Siding,
                    );
                }
            }
            Some(LivestockTile::Door) => {
                skin_tile(&mut siding, &mut outside, farm, p, base, true);
                let open = world.door_open(p);
                door(&mut outside, farm, p, base, open);
                door(&mut low, farm, p, base, open);
            }
            Some(LivestockTile::Gate) => gate(&mut low, farm, p, base, world.door_open(p)),
            _ => {}
        }
    }
    for item in farm
        .fences
        .iter()
        .filter(|part| part.point.chunk() == coord)
    {
        let at = ground(item.point) - origin + Vec3::Y * FLOOR;
        for (yes, axis) in [(item.x_axis, Vec3::X), (item.y_axis, Vec3::Z)] {
            if yes {
                rail(&mut low, at, axis, 1., false);
            }
        }
    }
    if farm.feed.point.chunk() == coord {
        let feed = farm.feed;
        let mount = ground(feed.point) - origin + Vec3::Y * FLOOR;
        fittings.push(fixture(feed, origin, HOPPER));
        let back = face(feed.facing) * Vec3::Z;
        let start = mount + Vec3::Y * 0.352 + back * 0.335;
        let leading = mount + Vec3::Y * 1.78 + back * 1.51;
        let tube = leading - start;
        let direction = tube.normalize();
        let side = direction.cross(Vec3::Y).normalize();
        let up = side.cross(direction);
        fittings.push(ImportedFixture {
            path: AUGER,
            pose: Transform::from_translation((start + leading) * 0.5 - up * 0.102)
                .with_rotation(Quat::from_mat3(&Mat3::from_cols(direction, up, side)))
                .with_scale(Vec3::new(tube.length(), 1., 1.)),
        });
        low.surface_box(
            leading - Vec3::Y * 0.86,
            Vec3::new(0.13, 1.72, 0.13),
            color([0.41, 0.45, 0.42], 1.),
            Surface::Siding,
        );
    }
    for pen in &farm.pens {
        for (station, path) in [(pen.feeder, FEEDER), (pen.drinker, DRINKER)] {
            if station.point.chunk() == coord {
                fittings.push(fixture(station, origin, path));
            }
        }
    }
    // Cross-trusses hold the over-aisle work lights. Their ends bear on the signed barn wall.
    let cross = across(farm);
    let width = cross.dot(ground(farm.volume.max) - ground(farm.volume.min)) + 1.;
    for &p in farm.aisle.iter().filter(|p| p.chunk() == coord) {
        let d = depth(farm).dot(ground(p) - ground(farm.id)) as i32;
        if cross.dot(ground(p) - ground(farm.id)).abs() > 0.1 || d < 5 || d.rem_euclid(8) != 5 {
            continue;
        }
        let center = ground(p) - origin + Vec3::Y * (FLOOR + 3.29);
        let beam = Vec3::new(0.118, 0.18, 0.118) + cross * width;
        low.surface_box(
            center,
            beam,
            color([0.49, 0.495, 0.45], 1.),
            Surface::Siding,
        );
        for distance in [-width * 0.31, 0., width * 0.31] {
            let mount = center + cross * distance;
            let fixture = mount - Vec3::Y * 0.125;
            low.surface_box(
                fixture,
                Vec3::new(0.34, 0.10, 0.34) + cross * 0.93,
                color([0.68, 0.69, 0.60], 1.),
                Surface::Siding,
            );
            low.surface_box(
                fixture - Vec3::Y * 0.047,
                Vec3::new(0.24, 0.018, 0.24) + cross * 0.91,
                color([0.88, 0.83, 0.66], 1.),
                Surface::Siding,
            );
            commands.spawn((
                PointLight {
                    color: Color::srgb(0.96, 0.92, 0.83),
                    intensity: 42_000.,
                    range: 8.4,
                    radius: 0.38,
                    ..default()
                },
                Transform::from_translation(mount - Vec3::Y * 0.24),
                ChildOf(interior),
            ));
        }
    }
    siding.spawn(
        commands,
        meshes,
        (FINISHES, 0),
        assets.material.clone(),
        exterior,
    );
    roof.spawn(
        commands,
        meshes,
        (FINISHES, 1),
        assets.material.clone(),
        exterior,
    );
    outside.spawn(commands, meshes, assets, exterior);
    low.spawn(commands, meshes, assets, interior);
    attach_imports(commands, interior, fittings);
    attach_hogs(commands, interior, farm, world, coord);
}

#[derive(Component)]
pub(crate) struct Hog {
    site: Point,
    id: u64,
    origin: Point,
    visual: Entity,
}

#[derive(Component)]
pub(crate) struct HogVisual;

fn attach_hogs(
    commands: &mut Commands,
    parent: Entity,
    farm: &LivestockFarm,
    world: &Sandbox,
    coord: ChunkCoord,
) {
    let mut stable = world.livestock_poses(farm.id);
    stable.retain(|pig| pig.at.min(pig.next).chunk() == coord);
    if stable.is_empty() {
        return;
    }
    let site = farm.id;
    commands.queue(move |world: &mut World| {
        if world.get_entity(parent).is_err() {
            return;
        }
        let Some(server) = world.get_resource::<AssetServer>().cloned() else {
            return;
        };
        for pig in stable {
            let position = ground(pig.at) - ground(coord.origin()) + Vec3::Y * FLOOR;
            let root = world
                .spawn((
                    Transform::from_translation(position).with_rotation(face(pig.facing)),
                    Visibility::Inherited,
                    ChildOf(parent),
                ))
                .id();
            let path = HOGS[((pig.id >> 9) & 1) as usize];
            // Single pooled visual per hog (replaces legacy 6-scene child swap).
            let visual = world
                .spawn((
                    HogVisual,
                    WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ChildOf(root),
                ))
                .id();
            world.entity_mut(root).insert(Hog {
                site,
                id: pig.id,
                origin: coord.origin(),
                visual,
            });
        }
    });
}

#[derive(Component)]
pub(crate) struct Truck {
    site: Point,
    origin: Point,
}

pub(super) fn attach_trucks(
    commands: &mut Commands,
    root: Entity,
    world: &Sandbox,
    coord: ChunkCoord,
) {
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    for farm in region
        .livestock_farms_in_chunk(coord)
        .filter(|farm| farm.id.chunk() == coord)
    {
        let site = farm.id;
        commands.queue(move |world: &mut World| {
            if world.get_entity(root).is_err() {
                return;
            }
            let Some(server) = world.get_resource::<AssetServer>() else {
                return;
            };
            let model = server.load(GltfAssetLabel::Scene(0).from_asset(TRUCK));
            world.spawn((
                Truck {
                    site,
                    origin: coord.origin(),
                },
                WorldAssetRoot(model),
                Transform::IDENTITY,
                Visibility::Hidden,
                ChildOf(root),
            ));
        });
    }
}

pub(crate) fn sync_hogs(
    exp: Res<Expedition>,
    mut hogs: Query<(&Hog, &mut Transform), Without<HogVisual>>,
    mut visuals: Query<&mut Transform, (With<HogVisual>, Without<Hog>)>,
) {
    let Some(id) = exp.world.active_building_plan().map(|p| p.id) else {
        return;
    };
    let herd = exp.world.livestock_poses(id);
    if herd.is_empty() {
        return;
    }
    let fraction = exp.world.tick_fraction();
    for (hog, mut root) in &mut hogs {
        if hog.site != id {
            continue;
        }
        let Some(pose) = herd.iter().find(|p| p.id == hog.id) else {
            continue;
        };
        let offset = ground(hog.origin);
        root.translation =
            (ground(pose.at) - offset).lerp(ground(pose.next) - offset, fraction) + Vec3::Y * FLOOR;
        root.rotation = face(pose.facing);
        if let Ok(mut local) = visuals.get_mut(hog.visual) {
            let phase = (fraction + ((hog.id & 7) as f32) * 0.125) * TAU;
            *local = match pose.activity {
                LivestockActivity::Walking => {
                    Transform::from_xyz(0.0, phase.sin().abs() * 0.032, 0.0)
                        .with_rotation(Quat::from_rotation_z(phase.cos() * 0.05))
                }
                LivestockActivity::Feeding => {
                    Transform::from_xyz(0.0, -0.02 + phase.sin().abs() * 0.015, 0.04)
                        .with_rotation(Quat::from_rotation_x(0.24))
                }
                LivestockActivity::Drinking => {
                    Transform::from_xyz(0.0, -0.03, 0.05).with_rotation(Quat::from_rotation_x(0.30))
                }
                LivestockActivity::Resting => {
                    Transform::from_xyz(0.0, -0.08, 0.0).with_scale(Vec3::new(1.04, 0.84, 1.02))
                }
                LivestockActivity::Waiting => Transform::IDENTITY,
            };
        }
    }
}

const MAX_POOLED_FAUNA: usize = 96;
const FAUNA_VIEW_RADIUS_M: i32 = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FaunaKind {
    PastureCattle,
    PastureChicken,
    Wildlife(AnimalSpecies),
}

impl FaunaKind {
    pub fn from_pasture(species: PastureSpecies) -> Self {
        match species {
            PastureSpecies::Cattle => Self::PastureCattle,
            PastureSpecies::Chicken => Self::PastureChicken,
        }
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct PooledFaunaSlot {
    pub kind: FaunaKind,
}

#[derive(Resource, Default)]
pub struct FaunaPool {
    meshes: BTreeMap<FaunaKind, Handle<Mesh>>,
    materials: BTreeMap<FaunaKind, Handle<StandardMaterial>>,
    pub slots: Vec<Entity>,
    pub active_count: usize,
    pub species_counts: BTreeMap<FaunaKind, usize>,
    cached_farms_chunk: Option<(u64, u32, ChunkCoord)>,
    cached_farms: Vec<Point>,
}

fn fauna_palette(kind: FaunaKind) -> ([u8; 3], [u8; 3]) {
    match kind {
        FaunaKind::PastureCattle => ([232, 224, 210], [52, 42, 36]),
        FaunaKind::PastureChicken => ([218, 174, 118], [186, 48, 38]),
        FaunaKind::Wildlife(AnimalSpecies::Deer) => ([158, 112, 72], [228, 218, 200]),
        FaunaKind::Wildlife(AnimalSpecies::Fox) => ([198, 92, 36], [236, 228, 216]),
        FaunaKind::Wildlife(AnimalSpecies::Hare) => ([148, 124, 96], [218, 204, 184]),
        FaunaKind::Wildlife(AnimalSpecies::Grouse) => ([116, 94, 68], [166, 134, 94]),
        FaunaKind::Wildlife(AnimalSpecies::Turkey) => ([78, 56, 44], [178, 52, 46]),
        FaunaKind::Wildlife(AnimalSpecies::Raccoon) => ([118, 120, 124], [42, 44, 48]),
        FaunaKind::Wildlife(AnimalSpecies::Mallard) => ([38, 108, 72], [148, 118, 86]),
        FaunaKind::Wildlife(AnimalSpecies::Heron) => ([168, 178, 188], [214, 168, 62]),
        FaunaKind::Wildlife(AnimalSpecies::Dog) => ([168, 116, 66], [84, 58, 38]),
        FaunaKind::Wildlife(AnimalSpecies::Cat) => ([212, 146, 78], [236, 230, 218]),
        FaunaKind::Wildlife(AnimalSpecies::Crow) => ([34, 36, 42], [58, 60, 68]),
        FaunaKind::Wildlife(AnimalSpecies::Rodent) => ([106, 94, 82], [188, 144, 136]),
    }
}

fn build_fauna_mesh(kind: FaunaKind) -> Mesh {
    let mut batch = Batch::default();
    let (body_rgb, accent_rgb) = fauna_palette(kind);
    let bcol = [
        f32::from(body_rgb[0]) / 255.0,
        f32::from(body_rgb[1]) / 255.0,
        f32::from(body_rgb[2]) / 255.0,
        1.0,
    ];
    let acol = [
        f32::from(accent_rgb[0]) / 255.0,
        f32::from(accent_rgb[1]) / 255.0,
        f32::from(accent_rgb[2]) / 255.0,
        1.0,
    ];
    match kind {
        FaunaKind::PastureCattle => {
            batch.surface_box(
                Vec3::new(0.0, 0.88, 0.0),
                Vec3::new(0.62, 0.68, 1.38),
                bcol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.0, 1.02, -0.82),
                Vec3::new(0.36, 0.38, 0.42),
                acol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(-0.24, 1.24, -0.82),
                Vec3::new(0.18, 0.08, 0.08),
                [0.85, 0.80, 0.68, 1.0],
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.24, 1.24, -0.82),
                Vec3::new(0.18, 0.08, 0.08),
                [0.85, 0.80, 0.68, 1.0],
                Surface::Siding,
            );
            for (lx, lz) in [(-0.22, -0.48), (0.22, -0.48), (-0.22, 0.48), (0.22, 0.48)] {
                batch.surface_box(
                    Vec3::new(lx, 0.28, lz),
                    Vec3::new(0.12, 0.56, 0.12),
                    acol,
                    Surface::Siding,
                );
            }
        }
        FaunaKind::PastureChicken
        | FaunaKind::Wildlife(
            AnimalSpecies::Grouse
            | AnimalSpecies::Turkey
            | AnimalSpecies::Mallard
            | AnimalSpecies::Crow,
        ) => {
            let s = match kind {
                FaunaKind::Wildlife(AnimalSpecies::Turkey) => 1.35,
                FaunaKind::Wildlife(AnimalSpecies::Crow) => 0.78,
                _ => 1.0,
            };
            batch.surface_box(
                Vec3::new(0.0, 0.22 * s, 0.0),
                Vec3::new(0.22 * s, 0.20 * s, 0.34 * s),
                bcol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.0, 0.36 * s, -0.15 * s),
                Vec3::new(0.12 * s, 0.14 * s, 0.14 * s),
                acol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.0, 0.34 * s, -0.25 * s),
                Vec3::new(0.05 * s, 0.05 * s, 0.10 * s),
                [0.88, 0.66, 0.24, 1.0],
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.0, 0.28 * s, 0.20 * s),
                Vec3::new(0.18 * s, 0.16 * s, 0.10 * s),
                acol,
                Surface::Siding,
            );
        }
        FaunaKind::Wildlife(AnimalSpecies::Heron) => {
            batch.surface_box(
                Vec3::new(0.0, 0.62, 0.0),
                Vec3::new(0.20, 0.22, 0.42),
                bcol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.0, 0.96, -0.18),
                Vec3::new(0.08, 0.44, 0.08),
                bcol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.0, 1.16, -0.32),
                Vec3::new(0.05, 0.05, 0.24),
                acol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(-0.06, 0.28, 0.0),
                Vec3::new(0.04, 0.56, 0.04),
                acol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.06, 0.28, 0.0),
                Vec3::new(0.04, 0.56, 0.04),
                acol,
                Surface::Siding,
            );
        }
        FaunaKind::Wildlife(AnimalSpecies::Deer) => {
            batch.surface_box(
                Vec3::new(0.0, 0.82, 0.0),
                Vec3::new(0.42, 0.44, 1.05),
                bcol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.0, 1.18, -0.46),
                Vec3::new(0.20, 0.42, 0.22),
                bcol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.0, 1.42, -0.54),
                Vec3::new(0.22, 0.20, 0.30),
                bcol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.0, 0.92, 0.54),
                Vec3::new(0.14, 0.14, 0.12),
                acol,
                Surface::Siding,
            );
            for (lx, lz) in [(-0.14, -0.36), (0.14, -0.36), (-0.14, 0.36), (0.14, 0.36)] {
                batch.surface_box(
                    Vec3::new(lx, 0.32, lz),
                    Vec3::new(0.08, 0.64, 0.08),
                    bcol,
                    Surface::Siding,
                );
            }
        }
        FaunaKind::Wildlife(AnimalSpecies::Hare | AnimalSpecies::Rodent) => {
            let s = if matches!(kind, FaunaKind::Wildlife(AnimalSpecies::Rodent)) {
                0.65
            } else {
                1.0
            };
            batch.surface_box(
                Vec3::new(0.0, 0.14 * s, 0.0),
                Vec3::new(0.18 * s, 0.18 * s, 0.32 * s),
                bcol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.0, 0.22 * s, -0.16 * s),
                Vec3::new(0.12 * s, 0.12 * s, 0.14 * s),
                bcol,
                Surface::Siding,
            );
            if matches!(kind, FaunaKind::Wildlife(AnimalSpecies::Hare)) {
                batch.surface_box(
                    Vec3::new(-0.04, 0.36, -0.14),
                    Vec3::new(0.04, 0.18, 0.04),
                    acol,
                    Surface::Siding,
                );
                batch.surface_box(
                    Vec3::new(0.04, 0.36, -0.14),
                    Vec3::new(0.04, 0.18, 0.04),
                    acol,
                    Surface::Siding,
                );
            } else {
                batch.surface_box(
                    Vec3::new(0.0, 0.06, 0.20),
                    Vec3::new(0.03, 0.03, 0.22),
                    acol,
                    Surface::Siding,
                );
            }
        }
        FaunaKind::Wildlife(
            AnimalSpecies::Fox | AnimalSpecies::Raccoon | AnimalSpecies::Dog | AnimalSpecies::Cat,
        ) => {
            let s = match kind {
                FaunaKind::Wildlife(AnimalSpecies::Dog) => 1.15,
                FaunaKind::Wildlife(AnimalSpecies::Cat) => 0.80,
                _ => 0.95,
            };
            batch.surface_box(
                Vec3::new(0.0, 0.36 * s, 0.0),
                Vec3::new(0.28 * s, 0.26 * s, 0.62 * s),
                bcol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.0, 0.46 * s, -0.34 * s),
                Vec3::new(0.20 * s, 0.20 * s, 0.22 * s),
                bcol,
                Surface::Siding,
            );
            batch.surface_box(
                Vec3::new(0.0, 0.38 * s, 0.42 * s),
                Vec3::new(0.10 * s, 0.10 * s, 0.34 * s),
                acol,
                Surface::Siding,
            );
            for (lx, lz) in [
                (-0.10 * s, -0.22 * s),
                (0.10 * s, -0.22 * s),
                (-0.10 * s, 0.22 * s),
                (0.10 * s, 0.22 * s),
            ] {
                batch.surface_box(
                    Vec3::new(lx, 0.13 * s, lz),
                    Vec3::new(0.07 * s, 0.26 * s, 0.07 * s),
                    acol,
                    Surface::Siding,
                );
            }
        }
    }
    batch.into_mesh()
}

struct FaunaRenderItem {
    source: WildlifeSource,
    id: u64,
    kind: FaunaKind,
    point: Point,
    facing: u8,
    bob_y: f32,
    pitch: f32,
    flatten_y: f32,
}

pub(crate) fn sync_fauna(
    mut commands: Commands,
    exp: Res<Expedition>,
    mut pool: ResMut<FaunaPool>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut slots: Query<(
        &mut PooledFaunaSlot,
        &mut WildlifeSource,
        &mut Mesh3d,
        &mut MeshMaterial3d<StandardMaterial>,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let (Some(mut meshes), Some(mut materials)) = (meshes, materials) else {
        return;
    };

    // Ensure species meshes + shared matte PBR materials are cached once.
    if pool.meshes.is_empty() {
        let mut kinds = vec![FaunaKind::PastureCattle, FaunaKind::PastureChicken];
        for sp in AnimalSpecies::ALL {
            kinds.push(FaunaKind::Wildlife(sp));
        }
        for kind in kinds {
            let mesh = meshes.add(build_fauna_mesh(kind));
            let mat = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.85,
                reflectance: 0.22,
                ..default()
            });
            pool.meshes.insert(kind, mesh);
            pool.materials.insert(kind, mat);
        }
    }

    let world = &exp.world;
    let player = world.player();
    let player_chunk = player.chunk();
    let fraction = world.tick_fraction();
    let farm_key = (world.seed(), world.generation_version(), player_chunk);
    if pool.cached_farms_chunk != Some(farm_key) {
        pool.cached_farms_chunk = Some(farm_key);
        pool.cached_farms.clear();
        if let WorldSource::Region(region) = world.worldgen() {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let c = ChunkCoord::new(player_chunk.x + dx, player_chunk.y + dy);
                    for farm in region.livestock_farms_in_chunk(c) {
                        if !pool.cached_farms.contains(&farm.id) {
                            pool.cached_farms.push(farm.id);
                        }
                    }
                }
            }
        }
    }
    let mut items: Vec<FaunaRenderItem> = Vec::new();

    for &farm_id in &pool.cached_farms {
        for pose in world.pasture_animal_poses(farm_id) {
            if pose.at.x.abs_diff(player.x) + pose.at.y.abs_diff(player.y)
                > FAUNA_VIEW_RADIUS_M as u32
            {
                continue;
            }
            let phase = (fraction + ((pose.id & 7) as f32) * 0.125) * TAU;
            let (bob_y, pitch, flatten_y) = match pose.activity {
                LivestockActivity::Walking => (phase.sin().abs() * 0.04, 0.0, 1.0),
                LivestockActivity::Feeding => (0.0, 0.26, 1.0),
                LivestockActivity::Drinking => (0.0, 0.30, 1.0),
                LivestockActivity::Resting => (-0.06, 0.0, 0.82),
                LivestockActivity::Waiting => (0.0, 0.0, 1.0),
            };
            items.push(FaunaRenderItem {
                source: WildlifeSource::Silent,
                id: pose.id,
                kind: FaunaKind::from_pasture(pose.species),
                point: pose.at,
                facing: pose.facing,
                bob_y,
                pitch,
                flatten_y,
            });
        }
    }

    for agent in world.fauna_near(player, FAUNA_VIEW_RADIUS_M) {
        let phase = (fraction + f32::from((agent.id & 7) as u8) * 0.125) * TAU;
        let (bob_y, pitch, flatten_y) = match agent.activity {
            AnimalActivity::Fleeing => (phase.sin().abs() * 0.09, -0.10, 1.0),
            AnimalActivity::Grazing | AnimalActivity::Foraging | AnimalActivity::Scavenging => {
                (phase.sin().abs() * 0.02, 0.22, 1.0)
            }
            AnimalActivity::Drinking => (0.0, 0.28, 1.0),
            AnimalActivity::Sleeping => (-0.05, 0.0, 0.78),
            AnimalActivity::Idle => (0.0, 0.0, 1.0),
        };
        items.push(FaunaRenderItem {
            source: WildlifeSource::Agent(agent),
            id: u64::from(agent.id) | (1u64 << 62),
            kind: FaunaKind::Wildlife(agent.species),
            point: agent.pos,
            facing: agent.facing,
            bob_y,
            pitch,
            flatten_y,
        });
    }

    items.sort_unstable_by_key(|item| {
        let dx = i64::from(item.point.x - player.x);
        let dy = i64::from(item.point.y - player.y);
        (dx * dx + dy * dy, item.id, item.kind)
    });
    items.truncate(MAX_POOLED_FAUNA);

    pool.active_count = items.len();
    let FaunaPool {
        meshes: pool_meshes,
        materials: pool_materials,
        slots: pool_slots,
        species_counts,
        ..
    } = &mut *pool;
    species_counts.clear();

    let item_pose = |item: &FaunaRenderItem| {
        let mut pos = ground_rel(item.point, exp.render_origin);
        if matches!(item.kind, FaunaKind::Wildlife(_)) {
            // Ground the mesh and the sound source together on sloping habitat.
            pos.y = terrain_y(world, exp.render_origin, pos.x, pos.z);
        }
        pos.y += FLOOR + item.bob_y;
        let rot = face(item.facing) * Quat::from_rotation_x(item.pitch);
        Transform::from_translation(pos)
            .with_rotation(rot)
            .with_scale(Vec3::new(1.0, item.flatten_y, 1.0))
    };

    for (idx, &entity) in pool_slots.iter().enumerate() {
        let Ok((mut slot, mut source, mut mesh3d, mut mat3d, mut transform, mut vis)) =
            slots.get_mut(entity)
        else {
            continue;
        };
        if let Some(item) = items.get(idx) {
            source.set_if_neq(item.source);
            *species_counts.entry(item.kind).or_insert(0) += 1;
            if slot.kind != item.kind {
                slot.kind = item.kind;
                if let Some(mesh) = pool_meshes.get(&item.kind) {
                    mesh3d.0 = mesh.clone();
                }
                if let Some(mat) = pool_materials.get(&item.kind) {
                    mat3d.0 = mat.clone();
                }
            }
            let next_tf = item_pose(item);
            if !transform.translation.abs_diff_eq(next_tf.translation, 1e-4)
                || !transform.rotation.abs_diff_eq(next_tf.rotation, 1e-4)
                || !transform.scale.abs_diff_eq(next_tf.scale, 1e-4)
            {
                *transform = next_tf;
            }
            vis.set_if_neq(Visibility::Inherited);
        } else {
            source.set_if_neq(WildlifeSource::Silent);
            vis.set_if_neq(Visibility::Hidden);
        }
    }

    if pool_slots.len() < items.len() {
        for item in &items[pool_slots.len()..] {
            if let (Some(mesh), Some(mat)) = (
                pool_meshes.get(&item.kind).cloned(),
                pool_materials.get(&item.kind).cloned(),
            ) {
                *species_counts.entry(item.kind).or_insert(0) += 1;
                let entity = commands
                    .spawn((
                        PooledFaunaSlot { kind: item.kind },
                        item.source,
                        Mesh3d(mesh),
                        MeshMaterial3d(mat),
                        item_pose(item),
                        Visibility::Inherited,
                    ))
                    .id();
                pool_slots.push(entity);
            }
        }
    }
}

pub(crate) fn sync_trucks(
    exp: Res<Expedition>,
    mut trucks: Query<(&Truck, &mut Transform, &mut Visibility)>,
) {
    let WorldSource::Region(region) = exp.world.worldgen() else {
        return;
    };
    for (truck, mut pose, mut vis) in &mut trucks {
        let Some((farm, point)) = region.livestock_farm(truck.site).zip(
            exp.world
                .livestock_farm_stock(truck.site)
                .and_then(|s| s.truck),
        ) else {
            *vis = Visibility::Hidden;
            continue;
        };
        let path = &farm.truck_route;
        if let Some(index) = path.iter().position(|p| *p == point) {
            let from = ground(path[index.saturating_sub(2)]);
            let to = ground(path[(index + 2).min(path.len() - 1)]);
            pose.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, (to - from).normalize());
        }
        pose.translation = ground(point) - ground(truck.origin);
        *vis = Visibility::Inherited;
    }
}
