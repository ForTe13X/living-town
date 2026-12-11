//! Fixtures and render poses for the signed dry-grocery delivery.
use super::*;
use crate::Expedition;
use compound_grocery::{
    delivery::{self as grocery_delivery, VanShell},
    grocery_clerk::{Clerk, ClerkLoad, ClerkMotion},
};
use sandbox_world::{
    preserves_market::{PreservesMarketPhase, PreservesMarketUnloader},
    stock::{ItemKind, StockContainer},
};
use std::collections::BTreeMap;
use worldgen::{
    furnishing::InteriorUse,
    regional::{CompoundGroceryFixture, PreservesMarket},
};

pub(super) const CASE: &str = "kits/models/corrugated194-sealed-carton.glb";
pub(super) const TRAY: &str = "kits/models/preserves196-tray.glb";
const BENCH: &str = "kits/models/preserves196-bench.glb";
const SHELF: &str = "kits/models/preserves196-shelf.glb";
const JAR: &str = "kits/models/preserves196-jar.glb";
const CASE_POCKETS: [Vec3; PreservesMarket::CASE_CAPACITY as usize] =
    [Vec3::new(-0.224, 0.226, 0.), Vec3::new(0.224, 0.226, 0.)];
const JAR_POCKETS: [Vec3; PreservesMarket::SHELF_CAPACITY as usize] = [
    Vec3::new(-0.164, 0.914, -0.055),
    Vec3::new(0.164, 0.914, -0.055),
    Vec3::new(-0.164, 1.274, -0.055),
    Vec3::new(0.164, 1.274, -0.055),
    Vec3::new(-0.164, 0.514, -0.055),
    Vec3::new(0.164, 0.514, -0.055),
];

#[derive(Default)]
pub(super) struct Models {
    jar: Handle<WorldAsset>,
    pub(super) tray: Handle<WorldAsset>,
}

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        Self {
            jar: server.load(GltfAssetLabel::Scene(0).from_asset(JAR)),
            tray: server.load(GltfAssetLabel::Scene(0).from_asset(TRAY)),
        }
    }
}

fn direction(facing: u8) -> Quat {
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing))
}

fn supported(fixture: CompoundGroceryFixture, origin: Point) -> Transform {
    Transform::from_translation(ground(fixture.point) - ground(origin) + Vec3::Y * FLOOR)
        .with_rotation(direction(fixture.facing))
}

pub(super) fn site(world: &Sandbox, id: Point) -> Option<&PreservesMarket> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region
        .preserves_market(id)
        .filter(|market| market.grocer == id)
}

pub(super) fn replaces(market: &PreservesMarket, point: Point) -> bool {
    [market.receiver.point, market.sales.point].contains(&point)
}

pub(super) fn fixtures(
    market: &PreservesMarket,
    origin: Point,
    chunk: ChunkCoord,
) -> impl Iterator<Item = ImportedFixture> {
    [(market.receiver, BENCH), (market.sales, SHELF)]
        .into_iter()
        .filter(move |(fixture, _)| fixture.point.chunk() == chunk)
        .map(move |(fixture, path)| ImportedFixture {
            path,
            pose: supported(fixture, origin),
        })
}

pub(super) fn sale_stock(market: &PreservesMarket, at: StoreyPosition) -> bool {
    at.level == 0 && at.point == market.sales.point
}

pub(super) fn place_jars(
    commands: &mut Commands,
    models: &Models,
    container: &StockContainer,
    parent: Entity,
) {
    let jars = jar_count(container);
    for &pocket in JAR_POCKETS.iter().take(jars) {
        commands.spawn((
            WorldAssetRoot(models.jar.clone()),
            Transform::from_translation(pocket),
            ChildOf(parent),
        ));
    }
}

fn jar_count(container: &StockContainer) -> usize {
    container
        .stacks
        .iter()
        .find(|stack| stack.item == ItemKind::Preserves)
        .map_or(0, |stack| usize::from(stack.quantity))
}

pub(super) fn grip(world: &Sandbox, before: &StockContainer, item: ItemKind) -> Option<Vec3> {
    let market = site(world, world.active_building_plan()?.id)?;
    if item != ItemKind::Preserves || !sale_stock(market, before.at) {
        return None;
    }
    let after = world
        .stock_within_reach()
        .into_iter()
        .find(|bin| bin.at == before.at)?;
    let pocket = jar_count(before).max(jar_count(&after)).checked_sub(1)?;
    let contact = *JAR_POCKETS.get(pocket)? + Vec3::Y * 0.105;
    Some(ground(before.at.point) - ground(world.player()) + direction(before.facing) * contact)
}

fn model(
    commands: &mut Commands,
    server: &AssetServer,
    parent: Entity,
    path: &'static str,
    pose: Transform,
) -> Entity {
    commands
        .spawn((
            WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
            pose,
            ChildOf(parent),
        ))
        .id()
}

#[derive(Component)]
pub(crate) struct ReceivingCase {
    id: Point,
    pocket: usize,
}

pub(super) fn attach_receiving(
    market: &PreservesMarket,
    commands: &mut Commands,
    parent: Entity,
    coord: ChunkCoord,
    active: Option<Point>,
) {
    if market.receiver.point.chunk() != coord {
        return;
    }
    let base = supported(market.receiver, coord.origin());
    let group = commands.spawn((Transform::IDENTITY, ChildOf(parent))).id();
    mark_cutaway(commands, group, market.grocer, true, active);
    let id = market.converter;
    for (pocket, at) in CASE_POCKETS.into_iter().enumerate() {
        let pose = base.mul_transform(Transform::from_translation(at));
        commands.queue(move |world: &mut World| {
            if let Some(server) = world.get_resource::<AssetServer>() {
                let case = server.load(GltfAssetLabel::Scene(0).from_asset(CASE));
                world.spawn((
                    ReceivingCase { id, pocket },
                    WorldAssetRoot(case),
                    pose,
                    Visibility::Hidden,
                    ChildOf(group),
                ));
            }
        });
    }
}

struct Unloader {
    root: Entity,
    body: Clerk,
    carton: Entity,
}

impl Unloader {
    fn spawn(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut inhabited::CharacterAssetPool,
        server: &AssetServer,
        id: Point,
    ) -> Self {
        let root = commands
            .spawn((Transform::IDENTITY, Visibility::Inherited))
            .id();
        let body = Clerk::attach_for_pooled(
            commands,
            meshes,
            assets,
            pool,
            root,
            visual_sample(196, id),
            InteriorUse::Retail,
        );
        let carton = model(commands, server, root, CASE, Transform::IDENTITY);
        Self { root, body, carton }
    }

    fn project(
        &self,
        commands: &mut Commands,
        transforms: &mut Query<&mut Transform>,
        visibilities: &mut Query<&mut Visibility, Without<ReceivingCase>>,
        world: &Sandbox,
        market: &PreservesMarket,
        origin: Point,
        worker: PreservesMarketUnloader,
    ) {
        let center = |point| {
            let y = if world.worldgen().building_id_at(point) == Some(market.grocer) {
                FLOOR
            } else if world.tile(point).terrain == Terrain::Pavement {
                PAVEMENT_HEIGHT
            } else {
                0.
            };
            ground(point) - ground(origin) + Vec3::Y * y
        };
        let walking = worker.at != worker.next && !worker.waiting;
        let fraction = if walking { world.tick_fraction() } else { 0. };
        let position = center(worker.at).lerp(center(worker.next), fraction);
        let metres = market
            .receiving
            .iter()
            .position(|&p| p == worker.at)
            .unwrap_or(0) as f32;
        let motion = ClerkMotion {
            walk_metres: metres + fraction,
            stride: (std::f32::consts::PI * fraction).sin(),
            load: if worker.cargo == 0 {
                ClerkLoad::Empty
            } else {
                ClerkLoad::Carry
            },
        };
        let root_pose =
            Transform::from_translation(position).with_rotation(direction(worker.facing));
        if let Ok(mut t) = transforms.get_mut(self.root) {
            *t = root_pose;
        } else {
            commands.entity(self.root).insert(root_pose);
        }
        self.body.apply_poses(motion, commands, transforms);
        if let Some(pose) = motion.crate_pose() {
            if let Ok(mut t) = transforms.get_mut(self.carton) {
                *t = pose;
            } else {
                commands.entity(self.carton).insert(pose);
            }
            if let Ok(mut vis) = visibilities.get_mut(self.carton) {
                vis.set_if_neq(Visibility::Inherited);
            } else {
                commands.entity(self.carton).insert(Visibility::Inherited);
            }
        } else if let Ok(mut vis) = visibilities.get_mut(self.carton) {
            vis.set_if_neq(Visibility::Hidden);
        } else {
            commands.entity(self.carton).insert(Visibility::Hidden);
        }
    }
}

struct Van {
    shell: VanShell,
    cargo: Entity,
    worker: Option<Unloader>,
}

#[derive(Default)]
pub(crate) struct Fleet(BTreeMap<Point, Van>);

pub(crate) fn sync(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<ViewAssets>,
    server: Res<AssetServer>,
    mut pool: ResMut<inhabited::CharacterAssetPool>,
    exp: Res<Expedition>,
    mut fleet: Local<Fleet>,
    mut stacks: Query<(&ReceivingCase, &mut Visibility)>,
    mut transforms: Query<&mut Transform>,
    mut visibilities: Query<&mut Visibility, Without<ReceivingCase>>,
) {
    let world = &exp.world;
    for (case, mut visible) in &mut stacks {
        let show = world
            .preserves_market_status(case.id)
            .is_some_and(|status| case.pocket < usize::from(status.sealed_receiver));
        *visible = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }

    let mut previous = std::mem::take(&mut fleet.0);
    if let WorldSource::Region(region) = world.worldgen() {
        let active = world.active_building_plan().map(|plan| plan.id);
        let origin = exp.render_origin;
        for market in region.preserves_markets() {
            let Some(carrier) = world
                .preserves_market_status(market.converter)
                .and_then(|status| status.carrier)
            else {
                continue;
            };
            if !exp
                .views
                .get(&carrier.at.point.chunk())
                .is_some_and(|v| v.lod != Lod::Far)
                && !(active == Some(market.grocer) && carrier.unloader.is_some())
            {
                continue;
            }
            let mut van = previous.remove(&market.converter).unwrap_or_else(|| {
                let shell = VanShell::spawn(&mut commands, &server);
                let cargo = model(
                    &mut commands,
                    &server,
                    shell.root,
                    CASE,
                    Transform::IDENTITY,
                );
                Van {
                    shell,
                    cargo,
                    worker: None,
                }
            });
            let f = world.tick_fraction();
            let a = grocery_delivery::center(world, origin, carrier.at);
            let b = grocery_delivery::center(world, origin, carrier.next);
            let yaw = grocery_delivery::heading(carrier.at)
                .slerp(grocery_delivery::heading(carrier.next), f);
            let open = carrier.phase == PreservesMarketPhase::Unloading;
            van.shell.show(
                &mut commands,
                &mut transforms,
                &mut visibilities,
                Transform::from_translation(a.lerp(b, f)).with_rotation(yaw),
                open,
            );
            let cargo_pose = Transform::from_translation(grocery_delivery::SILL)
                .with_rotation(Quat::from_rotation_y(std::f32::consts::PI));
            let cargo_vis = if open
                && carrier.cargo > 0
                && carrier.unloader.is_none_or(|worker| worker.cargo == 0)
            {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if let Ok(mut t) = transforms.get_mut(van.cargo) {
                *t = cargo_pose;
            } else {
                commands.entity(van.cargo).insert(cargo_pose);
            }
            if let Ok(mut vis) = visibilities.get_mut(van.cargo) {
                vis.set_if_neq(cargo_vis);
            } else {
                commands.entity(van.cargo).insert(cargo_vis);
            }
            let worker = carrier.unloader.filter(|worker| {
                active == Some(market.grocer)
                    || world.worldgen().building_id_at(worker.at) != Some(market.grocer)
            });
            if let Some(worker) = worker {
                van.worker
                    .get_or_insert_with(|| {
                        Unloader::spawn(
                            &mut commands,
                            &mut meshes,
                            &assets,
                            &mut pool,
                            &server,
                            market.grocer,
                        )
                    })
                    .project(
                        &mut commands,
                        &mut transforms,
                        &mut visibilities,
                        world,
                        market,
                        origin,
                        worker,
                    );
            } else if let Some(worker) = van.worker.take() {
                commands.entity(worker.root).despawn();
            }
            fleet.0.insert(market.converter, van);
        }
    }
    for van in previous.into_values() {
        commands.entity(van.shell.root).despawn();
        if let Some(worker) = van.worker {
            commands.entity(worker.root).despawn();
        }
    }
}
