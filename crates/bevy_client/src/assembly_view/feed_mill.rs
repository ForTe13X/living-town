//! Textured industrial shells and equipment fitted to the signed feed-mill plans.
use super::cladding::Cladding;
use super::*;
use crate::Expedition;
use worldgen::regional::{FeedEquipmentKind, FeedMill, FeedTile, FeedVolume, FeedZone};

const FINISHES: &str = "kits/models/feed159-shell-finishes.glb";
const EXHAUST: &str = "kits/models/feed159-exhaust.glb";
const TRUCK: &str = "kits/models/grain158-truck.glb";
pub(super) const DECK: (Vec3, Vec2) = (Vec3::new(0., 0.360, -0.135), Vec2::new(0.620, 0.300));

pub(super) fn tile(
    geom: &mut ChunkGeometry,
    site: &FeedMill,
    role: FeedTile,
    point: Point,
    seed: u64,
) {
    let base = ground(point) - ground(point.chunk().origin());
    if role == FeedTile::Vehicle {
        if [site.corn_truck, site.meal_truck, site.finished_truck].contains(&point) {
            let cross = across(site);
            let span = Vec2::new(0.095 + 1.72 * cross.x, 0.095 + 1.72 * cross.z);
            let along = Vec3::new(cross.z, 0., cross.x);
            let paint = color(
                if point == site.finished_truck {
                    [0.75, 0.75, 0.65]
                } else {
                    [0.74, 0.56, 0.21]
                },
                1.,
            );
            for side in [-0.37, 0.37] {
                geom.decor
                    .horizontal(base + Vec3::Y * 0.019 + along * side, span, paint);
            }
        }
        return;
    }
    if !role.is_building() && role != FeedTile::Staff {
        return;
    }
    if role == FeedTile::Staff {
        geom.decor.horizontal(
            base + Vec3::Y * (PAVEMENT_HEIGHT + 0.004),
            Vec2::splat(0.70),
            color([0.57, 0.50, 0.30], 1.),
        );
        return;
    }
    let slab = color(
        [0.49, 0.49, 0.46],
        0.96 + 0.07 * unit(visual_sample(seed, point)),
    );
    let floor = if geom.habitat_trees {
        geom.ground_surfaces.with(Surface::Concrete)
    } else {
        &mut geom.ground
    };
    floor.horizontal(base + Vec3::Y * FLOOR, Vec2::ONE, slab);
    if matches!(role, FeedTile::Fixture(_)) {
        let ink = color([0.60, 0.49, 0.23], 1.);
        for edge in [-0.476, 0.476] {
            geom.decor.horizontal(
                base + Vec3::new(0., FLOOR + 0.004, edge),
                Vec2::new(0.99, 0.037),
                ink,
            );
            geom.decor.horizontal(
                base + Vec3::new(edge, FLOOR + 0.004, 0.),
                Vec2::new(0.037, 0.92),
                ink,
            );
        }
    } else if site.operating_route.contains(&point) {
        let ink = color([0.34, 0.41, 0.36], 1.);
        geom.decor
            .horizontal(base + Vec3::Y * (FLOOR + 0.004), Vec2::splat(0.54), ink);
        for (dx, dz) in SIDES {
            let neighbor = Point::new(point.x + dx, point.y + dz);
            if site
                .operating_route
                .windows(2)
                .any(|edge| edge == [point, neighbor] || edge == [neighbor, point])
            {
                geom.decor.horizontal(
                    base + Vec3::new(dx as f32 * 0.385, FLOOR + 0.004, dz as f32 * 0.385),
                    Vec2::new(
                        0.54 - 0.31 * dx.unsigned_abs() as f32,
                        0.54 - 0.31 * dz.unsigned_abs() as f32,
                    ),
                    ink,
                );
            }
        }
    }
}

fn volume(site: &FeedMill, point: Point) -> Option<FeedVolume> {
    site.volumes.iter().copied().find(|vol| {
        (vol.min.x..=vol.max.x).contains(&point.x) && (vol.min.y..=vol.max.y).contains(&point.y)
    })
}

fn across(site: &FeedMill) -> Vec3 {
    Vec3::new(
        site.inward[1].unsigned_abs() as f32,
        0.,
        site.inward[0].unsigned_abs() as f32,
    )
}

fn roof_slope(site: &FeedMill, vol: FeedVolume) -> f32 {
    0.82 / (across(site).dot(ground(vol.max) - ground(vol.min)) + 1.)
}

fn roof_y(site: &FeedMill, vol: FeedVolume, point: Vec3) -> f32 {
    FLOOR
        + f32::from(vol.height)
        + roof_slope(site, vol) * (across(site).dot(point - ground(vol.min)) + 0.5)
}

fn walls(
    cladding: &mut Cladding,
    site: &FeedMill,
    vol: FeedVolume,
    point: Point,
    offset: Vec3,
    door: bool,
) {
    for (dx, dz) in SIDES {
        let next = Point::new(point.x + dx, point.y + dz);
        let other = volume(site, next);
        if other.is_some_and(|v| v.height >= vol.height) {
            continue;
        }
        let normal = Vec3::new(dx as f32, 0., dz as f32);
        let tangent = Vec3::Y.cross(normal);
        let center = ground(point) + normal * 0.5;
        let a = center - tangent * 0.5;
        let b = center + tangent * 0.5;
        let top_a = roof_y(site, vol, a);
        let top_b = roof_y(site, vol, b);
        let opening = if door { 2.36 } else { 0.32 };
        let low = |p| other.map_or(FLOOR + opening, |v| roof_y(site, v, p));
        let u = tangent.dot(center - ground(site.id));
        cladding.quad(
            [
                a + Vec3::Y * low(a) - offset,
                b + Vec3::Y * low(b) - offset,
                b + Vec3::Y * top_b - offset,
                a + Vec3::Y * top_a - offset,
            ],
            [
                [u - 0.5, low(a)],
                [u + 0.5, low(b)],
                [u + 0.5, top_b],
                [u - 0.5, top_a],
            ],
        );
    }
}

fn roof_tile(mesh: &mut Cladding, site: &FeedMill, vol: FeedVolume, point: Point, offset: Vec3) {
    let center = ground(point);
    let corners = [(-0.5, -0.5), (-0.5, 0.5), (0.5, 0.5), (0.5, -0.5)]
        .map(|(x, z)| center + Vec3::new(x, 0., z));
    let cross = across(site);
    let along = cross.cross(Vec3::Y);
    mesh.quad(
        corners.map(|p| p + Vec3::Y * roof_y(site, vol, p) - offset),
        corners.map(|p| {
            let delta = p - ground(site.id);
            [cross.dot(delta), along.dot(delta)]
        }),
    );
}

fn louvers(batch: &mut Batch, site: &FeedMill, vol: FeedVolume, point: Point, base: Vec3) {
    let center = (ground(vol.min) + ground(vol.max)) * 0.5;
    let inward = Vec3::new(site.inward[0] as f32, 0., site.inward[1] as f32);
    if inward.dot(ground(point) - center).abs() >= 0.51 || vol.zone != FeedZone::Process {
        return;
    }
    for (dx, dz) in SIDES {
        if volume(site, Point::new(point.x + dx, point.y + dz)).is_some() {
            continue;
        }
        let normal = Vec3::new(dx as f32, 0., dz as f32);
        let front = base + normal * 0.512 + Vec3::Y * (f32::from(vol.height) - 2.32);
        let turn = Quat::from_rotation_arc(Vec3::Z, normal);
        batch.surface_oriented_box(
            front,
            Vec3::new(0.82, 0.72, 0.09),
            turn,
            color([0.18, 0.23, 0.24], 1.),
            Surface::Siding,
        );
        for index in -3..=3 {
            batch.surface_oriented_box(
                front + normal * 0.06 + Vec3::Y * index as f32 * 0.087,
                Vec3::new(0.727, 0.031, 0.066),
                turn,
                color([0.37, 0.41, 0.41], 1.),
                Surface::Siding,
            );
        }
    }
}
fn service_wall(
    commands: &mut Commands,
    batch: &mut Batch,
    site: &FeedMill,
    point: Point,
    base: Vec3,
    parent: Entity,
) {
    let [dx, dz] = site.inward;
    let along = (point.x - site.id.x) * dx + (point.y - site.id.y) * dz;
    if along < 3 || along.rem_euclid(8) != 3 {
        return;
    }
    let across = across(site);
    let side = across.dot(ground(point) - ground(site.id)).signum();
    let outer = side * across;
    if volume(
        site,
        Point::new(point.x + outer.x as i32, point.y + outer.z as i32),
    )
    .is_some()
    {
        return;
    }
    let rotation = Quat::from_rotation_arc(Vec3::Z, outer);
    let trim = color([0.42, 0.44, 0.42], 1.);
    batch.surface_oriented_box(
        base + Vec3::Y * 1.08,
        Vec3::new(0.74, 2.16, 0.86),
        rotation,
        trim,
        Surface::Siding,
    );
    batch.surface_oriented_box(
        base - outer * 0.442 + Vec3::Y * 1.32,
        Vec3::new(0.38, 0.54, 0.065),
        rotation,
        color([0.234, 0.32, 0.31], 1.),
        Surface::Siding,
    );
    batch.surface_oriented_box(
        base - outer * 0.49 + Vec3::Y * 1.35,
        Vec3::new(0.16, 0.18, 0.03),
        rotation,
        color([0.70, 0.59, 0.32], 1.),
        Surface::Siding,
    );
    batch.surface_oriented_box(
        base - outer * 0.46 + Vec3::Y * 1.86,
        Vec3::new(0.61, 0.12, 0.17),
        rotation,
        color([0.57, 0.59, 0.51], 1.),
        Surface::Siding,
    );
    commands.spawn((
        PointLight {
            color: Color::srgb(0.93, 0.96, 0.89),
            intensity: 22_000.,
            range: 6.8,
            radius: 0.24,
            ..default()
        },
        Transform::from_translation(base - outer * 0.68 + Vec3::Y * 1.82),
        ChildOf(parent),
    ));
}
fn entry(batch: &mut Batch, site: &FeedMill, point: Point, base: Vec3, open: bool) {
    let normal = SIDES
        .into_iter()
        .find_map(|(dx, dz)| {
            volume(site, Point::new(point.x + dx, point.y + dz))
                .is_none()
                .then_some(Vec3::new(dx as f32, 0., dz as f32))
        })
        .unwrap_or(Vec3::NEG_Z);
    let tangent = Vec3::Y.cross(normal);
    let pose = Quat::from_rotation_arc(Vec3::Z, normal);
    let center = base + normal * 0.48;
    let trim = color([0.32, 0.35, 0.35], 1.);
    let steel = if point == site.id {
        [0.12, 0.29, 0.31]
    } else {
        [0.54, 0.49, 0.34]
    };
    for side in [-1., 1.] {
        batch.surface_oriented_box(
            center + tangent * side * 0.469 + Vec3::Y * 1.17,
            Vec3::new(0.062, 2.34, 0.12),
            pose,
            trim,
            Surface::Siding,
        );
    }
    batch.surface_oriented_box(
        center + Vec3::Y * 2.33,
        Vec3::new(1.0, 0.09, 0.13),
        pose,
        trim,
        Surface::Siding,
    );
    if !open {
        batch.surface_oriented_box(
            center + Vec3::Y * 1.14,
            Vec3::new(0.859, 2.28, 0.043),
            pose,
            color(steel, 1.),
            Surface::Sheet,
        );
        for level in 2..=14 {
            batch.surface_oriented_box(
                center + normal * 0.028 + Vec3::Y * level as f32 * 0.15,
                Vec3::new(0.846, 0.011, 0.018),
                pose,
                color(steel, 0.79),
                Surface::Sheet,
            );
        }
    }
}

pub(super) fn attach(
    site: &FeedMill,
    world: &Sandbox,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    parent: (Entity, ChunkCoord),
    active: Option<Point>,
) {
    let (root, coord) = parent;
    let offset = ground(coord.origin());
    let exterior = commands.spawn((Transform::IDENTITY, ChildOf(root))).id();
    mark_cutaway(commands, exterior, site.id, false, active);
    let interior = commands.spawn((Transform::IDENTITY, ChildOf(root))).id();
    mark_cutaway(commands, interior, site.id, true, active);
    let mut siding = Cladding::default();
    let mut roof = Cladding::default();
    let mut base_trim = Batch::default();
    let mut cutaway = Batch::default();
    let mut mounted = Vec::new();
    let mut exposed = Vec::new();
    let mut stock = Vec::new();
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    for &point in site.building.tiles.iter().filter(|p| p.chunk() == coord) {
        let Some(vol) = volume(site, point) else {
            continue;
        };
        roof_tile(&mut roof, site, vol, point, offset);
        let base = ground(point) - offset + Vec3::Y * FLOOR;
        match region.feed_mill_at(point).map(|(_, role)| role) {
            Some(FeedTile::Wall) => {
                walls(&mut siding, site, vol, point, offset, false);
                louvers(&mut base_trim, site, vol, point, base);
                let concrete = color([0.46, 0.46, 0.41], 1.);
                let poche = color([0.17, 0.18, 0.20], 1.);
                cutaway.surface_box(
                    base + Vec3::Y * 0.02,
                    Vec3::new(1., 0.04, 1.),
                    concrete,
                    Surface::Concrete,
                );
                let mut any_outer = false;
                for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                    let adj = Point::new(point.x + dx, point.y + dz);
                    if volume(site, adj).is_none() {
                        any_outer = true;
                        let n = Vec3::new(dx as f32, 0., dz as f32);
                        let sz = Vec3::new(
                            if dx != 0 { 0.20 } else { 1.0 },
                            0.38,
                            if dz != 0 { 0.20 } else { 1.0 },
                        );
                        let cap_sz = Vec3::new(sz.x + 0.016, 0.038, sz.z + 0.016);
                        cutaway.surface_box(
                            base + n * 0.40 + Vec3::Y * 0.19,
                            sz,
                            concrete,
                            Surface::Concrete,
                        );
                        cutaway.surface_box(
                            base + n * 0.40 + Vec3::Y * 0.399,
                            cap_sz,
                            poche,
                            Surface::Concrete,
                        );
                        base_trim.surface_box(
                            base + n * 0.40 + Vec3::Y * 0.16,
                            Vec3::new(sz.x, 0.32, sz.z),
                            concrete,
                            Surface::Concrete,
                        );
                    } else if matches!(
                        region.feed_mill_at(adj).map(|(_, r)| r),
                        Some(FeedTile::Wall | FeedTile::Door)
                    ) {
                        let axis = Vec3::new(dx as f32, 0., dz as f32);
                        let arm_sz = Vec3::new(0.11, 0.38, 0.11) + axis.abs() * 0.39;
                        cutaway.surface_box(
                            base + axis * 0.25 + Vec3::Y * 0.19,
                            arm_sz,
                            concrete,
                            Surface::Concrete,
                        );
                        cutaway.surface_box(
                            base + axis * 0.25 + Vec3::Y * 0.399,
                            Vec3::new(arm_sz.x + 0.014, 0.038, arm_sz.z + 0.014),
                            poche,
                            Surface::Concrete,
                        );
                    }
                }
                if !any_outer {
                    cutaway.surface_box(
                        base + Vec3::Y * 0.19,
                        Vec3::new(0.11, 0.38, 0.11),
                        concrete,
                        Surface::Concrete,
                    );
                }
                service_wall(commands, &mut cutaway, site, point, base, interior);
            }
            Some(FeedTile::Door) => {
                walls(&mut siding, site, vol, point, offset, true);
                entry(&mut base_trim, site, point, base, world.door_open(point));
                entry(&mut cutaway, site, point, base, world.door_open(point));
            }
            _ => {
                // Expose the upper flank of the higher process volume where it rises
                // above the low wings. All faces still follow signed building cells.
                if vol.zone == FeedZone::Process {
                    walls(&mut siding, site, vol, point, offset, false);
                    louvers(&mut base_trim, site, vol, point, base);
                }
            }
        }
    }
    for vol in site.volumes {
        let point = Point::new(
            (vol.min.x + vol.max.x).div_euclid(2),
            (vol.min.y + vol.max.y).div_euclid(2),
        );
        if point.chunk() != coord {
            continue;
        }
        let base = ground(point);
        let normal = (Vec3::Y - across(site) * roof_slope(site, vol)).normalize();
        exposed.push(ImportedFixture {
            path: EXHAUST,
            pose: Transform::from_translation(base - offset + Vec3::Y * roof_y(site, vol, base))
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, normal)),
        });
    }
    let mut previous = None;
    for part in &site.equipment {
        use FeedEquipmentKind::{Hammermill, Mixer, PelletPress};
        let stage = match part.kind {
            Hammermill => 0..3,
            Mixer => 3..6,
            PelletPress => 6..8,
            _ => continue,
        };
        let outlet = ground(part.point) - offset + Vec3::Y * (FLOOR + 2.64);
        if part.point.chunk() == coord {
            cutaway.surface_box(
                outlet - Vec3::Y * 0.74,
                Vec3::new(0.136, 1.64, 0.136),
                color([0.34, 0.39, 0.38], 1.),
                Surface::Siding,
            );
            if let Some(inlet) = previous {
                let vector: Vec3 = outlet - inlet;
                cutaway.surface_oriented_box(
                    outlet - vector * 0.5,
                    Vec3::new(vector.length(), 0.19, 0.27),
                    Quat::from_rotation_arc(Vec3::X, vector.normalize()),
                    color([0.40, 0.45, 0.44], 1.),
                    Surface::Siding,
                );
            }
            commands.spawn((
                StageLight {
                    site: site.id,
                    stage,
                },
                PointLight {
                    color: Color::srgb(0.82, 0.67, 0.25),
                    intensity: 0.,
                    range: 2.3,
                    ..default()
                },
                Transform::from_translation(outlet - Vec3::Y * 1.19),
                ChildOf(interior),
            ));
        }
        previous = Some(outlet);
    }
    for part in site
        .equipment
        .iter()
        .filter(|part| part.point.chunk() == coord)
    {
        use FeedEquipmentKind::*;
        let base = ground(part.point) - offset + Vec3::Y * FLOOR;
        let facing = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(part.facing));
        let pose = Transform::from_translation(base).with_rotation(facing);
        let path = match part.kind {
            CornWeigher | SoyWeigher => {
                let path = if part.kind == CornWeigher {
                    "kits/models/feed159-receiving.glb"
                } else {
                    "kits/models/feed159-soy-weigher.glb"
                };
                stock.push(outdoor_worktop::Worktop {
                    point: part.point,
                    path,
                    pose,
                    support: DECK,
                });
                continue;
            }
            Hammermill => "kits/models/feed159-hammermill.glb",
            Mixer => "kits/models/feed159-mixer.glb",
            PelletPress => "kits/models/feed159-pellet-press.glb",
            IngredientBin => "kits/models/feed159-ingredient-bin.glb",
            Packout => {
                stock.push(outdoor_worktop::Worktop {
                    point: part.point,
                    path: "kits/models/feed159-loadout.glb",
                    pose,
                    support: DECK,
                });
                continue;
            }
            FinishedStack => {
                // The pallets are returnable equipment. Finished stock itself
                // is projected from the ledger at the signed packout deck.
                for z in [-0.27, 0., 0.27] {
                    cutaway.surface_oriented_box(
                        base + Vec3::Y * 0.10 + facing * Vec3::Z * z,
                        Vec3::new(0.74, 0.11, 0.12),
                        facing,
                        color([0.39, 0.29, 0.19], 1.),
                        Surface::Siding,
                    );
                }
                continue;
            }
        };
        mounted.push(ImportedFixture { path, pose });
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
    base_trim.spawn(commands, meshes, assets, exterior);
    cutaway.spawn(commands, meshes, assets, interior);
    attach_imports(commands, exterior, exposed);
    attach_imports(commands, interior, mounted);
    outdoor_worktop::attach(commands, interior, stock);
}

#[derive(Component)]
pub(crate) struct FeedTruck {
    id: Point,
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
    for site in region
        .feed_mills_in_chunk(coord)
        .filter(|site| site.id.chunk() == coord)
    {
        let id = site.id;
        commands.queue(move |world: &mut World| {
            let Some(server) = world.get_resource::<AssetServer>() else {
                return;
            };
            let model = server.load(GltfAssetLabel::Scene(0).from_asset(TRUCK));
            world.spawn((
                FeedTruck {
                    id,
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

#[derive(Component)]
pub(crate) struct StageLight {
    site: Point,
    stage: std::ops::Range<u64>,
}

pub(crate) fn sync(
    exp: Res<Expedition>,
    mut trucks: Query<(&FeedTruck, &mut Transform, &mut Visibility)>,
    mut stages: Query<(&StageLight, &mut PointLight)>,
) {
    let tick = exp.world.inhabitant_tick();
    for (stage, mut light) in &mut stages {
        let batch = exp
            .world
            .feed_mill_stock(stage.site)
            .and_then(|stock| stock.batch);
        light.intensity =
            if batch.is_some_and(|b| stage.stage.contains(&tick.saturating_sub(b.prepared))) {
                48_000.
            } else {
                0.
            };
    }
    let WorldSource::Region(region) = exp.world.worldgen() else {
        return;
    };
    for (truck, mut pose, mut visible) in &mut trucks {
        let Some((site, stock)) = region
            .feed_mill(truck.id)
            .zip(exp.world.feed_mill_stock(truck.id))
        else {
            *visible = Visibility::Hidden;
            continue;
        };
        let hauling = stock.delivery.is_some_and(|delivery| {
            use sandbox_world::stock::FeedMaterial;
            delivery.material == FeedMaterial::SoybeanMeal
                && tick < delivery.onsite
                && region.oilseed_for_mill(truck.id).is_some()
        });
        let Some(point) = stock.truck.filter(|_| !hauling) else {
            *visible = Visibility::Hidden;
            continue;
        };
        let route = &site.truck_route;
        if let Some(index) = route.iter().position(|p| *p == point) {
            let vector = if let Some(next) = route.get(index + 1) {
                ground(*next) - ground(point)
            } else {
                ground(point) - ground(route[index.saturating_sub(1)])
            };
            pose.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, vector.normalize());
        }
        pose.translation = ground(point) - ground(truck.origin);
        *visible = Visibility::Inherited;
    }
}
