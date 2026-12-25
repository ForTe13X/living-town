//! Fixtures and render poses for the signed dry-grocery delivery.
use super::*;
use crate::{
    Expedition,
    character_cast::{Cc0PoseHint, CharacterAssetRegistry, SimCastActor},
};
use compound_grocery::{
    delivery::{self as grocery_delivery, VanShell},
    grocery_clerk::{self, ClerkLoad, ClerkMotion},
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
    id: u64,
    root: Entity,
    actor: Option<Entity>,
    carton: Entity,
}

impl Unloader {
    #[allow(clippy::too_many_arguments)]
    fn spawn(
        commands: &mut Commands,
        server: &AssetServer,
        registry: Option<&CharacterAssetRegistry>,
        id: Point,
        initial_pos: Vec3,
        initial_yaw: f32,
        motion: ClerkMotion,
        walking: bool,
    ) -> Self {
        let actor_id = visual_sample(196, id);
        let root = commands
            .spawn((Transform::IDENTITY, Visibility::Inherited))
            .id();
        let (posture, held_prop, move_speed) = motion.cc0_pose(walking, true);
        let actor = registry.map(|reg| {
            let dna = grocery_clerk::role_dna(actor_id, "Market Clerk", InteriorUse::Retail);
            grocery_clerk::spawn_transit_cc0_actor(
                commands,
                reg,
                format!("PreservesUnloaderCC0_{actor_id}"),
                format!("preserves_unloader_{actor_id}"),
                actor_id,
                dna,
                initial_pos,
                initial_yaw,
                posture,
                Cc0PoseHint::None,
                held_prop,
                true,
                (actor_id & 31) as f32 * 0.13,
                move_speed,
                Visibility::Inherited,
            )
        });
        let carton = model(commands, server, root, CASE, Transform::IDENTITY);
        Self {
            id: actor_id,
            root,
            actor,
            carton,
        }
    }

    fn despawn(self, commands: &mut Commands) {
        commands.entity(self.root).despawn();
        if let Some(actor) = self.actor {
            commands.entity(actor).despawn();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn project(
        &mut self,
        commands: &mut Commands,
        registry: Option<&CharacterAssetRegistry>,
        sim_actors: &mut Query<(&mut SimCastActor, &mut Transform)>,
        transforms: &mut Query<&mut Transform, Without<SimCastActor>>,
        visibilities: &mut Query<&mut Visibility, Without<ReceivingCase>>,
        position: Vec3,
        yaw_rad: f32,
        facing: u8,
        walking: bool,
        motion: ClerkMotion,
        dt: f32,
        elapsed_s: f32,
    ) {
        let root_pose = Transform::from_translation(position).with_rotation(direction(facing));
        if let Ok(mut t) = transforms.get_mut(self.root) {
            *t = root_pose;
        } else {
            commands.entity(self.root).insert(root_pose);
        }
        let (posture, held_prop, move_speed) = motion.cc0_pose(walking, true);
        if self.actor.is_none()
            && let Some(reg) = registry
        {
            let dna = grocery_clerk::role_dna(self.id, "Market Clerk", InteriorUse::Retail);
            self.actor = Some(grocery_clerk::spawn_transit_cc0_actor(
                commands,
                reg,
                format!("PreservesUnloaderCC0_{}", self.id),
                format!("preserves_unloader_{}", self.id),
                self.id,
                dna,
                position,
                yaw_rad,
                posture,
                Cc0PoseHint::None,
                held_prop,
                true,
                (self.id & 31) as f32 * 0.13,
                move_speed,
                Visibility::Inherited,
            ));
        } else if let Some(actor_ent) = self.actor
            && let Ok((mut actor, mut tf)) = sim_actors.get_mut(actor_ent)
        {
            grocery_clerk::update_transit_cc0_actor(
                &mut actor,
                &mut tf,
                position,
                yaw_rad,
                posture,
                Cc0PoseHint::None,
                move_speed,
                held_prop,
                dt,
                elapsed_s,
            );
        }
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

fn unloader_state(
    world: &Sandbox,
    market: &PreservesMarket,
    origin: Point,
    worker: PreservesMarketUnloader,
) -> (Vec3, f32, bool, ClerkMotion) {
    let center = |point| {
        let y = if world.worldgen().building_id_at(point) == Some(market.grocer) {
            FLOOR
        } else if world.tile(point).terrain == Terrain::Pavement {
            PAVEMENT_HEIGHT
        } else {
            0.
        };
        ground_rel(point, origin) + Vec3::Y * y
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
    let yaw_rad = grocery_clerk::cardinal_facing_yaw_rad(worker.facing);
    (position, yaw_rad, walking, motion)
}

struct Van {
    shell: VanShell,
    cargo: Entity,
    worker: Option<Unloader>,
}

#[derive(Default)]
pub(crate) struct Fleet(BTreeMap<Point, Van>);

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn sync(
    mut commands: Commands,
    server: Res<AssetServer>,
    registry: Option<Res<CharacterAssetRegistry>>,
    time: Res<Time>,
    exp: Res<Expedition>,
    mut fleet: Local<Fleet>,
    mut stacks: Query<(&ReceivingCase, &mut Visibility)>,
    mut sim_actors: Query<(&mut SimCastActor, &mut Transform)>,
    mut transforms: Query<&mut Transform, Without<SimCastActor>>,
    mut visibilities: Query<&mut Visibility, Without<ReceivingCase>>,
) {
    let world = &exp.world;
    let dt = time.delta_secs();
    let elapsed_s = time.elapsed_secs();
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
                let (position, yaw_rad, walking, motion) =
                    unloader_state(world, market, origin, worker);
                van.worker
                    .get_or_insert_with(|| {
                        Unloader::spawn(
                            &mut commands,
                            &server,
                            registry.as_deref(),
                            market.grocer,
                            position,
                            yaw_rad,
                            motion,
                            walking,
                        )
                    })
                    .project(
                        &mut commands,
                        registry.as_deref(),
                        &mut sim_actors,
                        &mut transforms,
                        &mut visibilities,
                        position,
                        yaw_rad,
                        worker.facing,
                        walking,
                        motion,
                        dt,
                        elapsed_s,
                    );
            } else if let Some(worker) = van.worker.take() {
                worker.despawn(&mut commands);
            }
            fleet.0.insert(market.converter, van);
        }
    }
    for van in previous.into_values() {
        commands.entity(van.shell.root).despawn();
        if let Some(worker) = van.worker {
            worker.despawn(&mut commands);
        }
    }
}
