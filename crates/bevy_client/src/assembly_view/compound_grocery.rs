//! Project the fitted receiving, storage and sales contacts without adding obstacles.
use super::*;
use crate::character_cast::{Cc0PoseHint, CharacterAssetRegistry, SimCastActor};
use sandbox_world::{
    site_cast_sim::{ActorHeldProp, ActorPosture},
    stock::{
        CompoundGroceryHandlerPose, CompoundGroceryTransferKind, GroceryHandlingPhase, ItemKind,
        StockContainer,
    },
};
use worldgen::{
    furnishing::InteriorUse,
    regional::{CompoundGrocery, CompoundGroceryKind},
};

use super::inhabited::stock::FittedTop;

#[path = "grocery_clerk.rs"]
pub(in crate::assembly_view) mod grocery_clerk;
use grocery_clerk::{ClerkLoad, ClerkMotion};
#[path = "grocery_delivery.rs"]
pub(super) mod delivery;

const RECEIVING_DECK: (Vec3, Vec2) = (Vec3::new(0., 0.850, -0.050), Vec2::new(0.660, 0.400));
pub(super) const CHECKOUT_DECK: (Vec3, Vec2) =
    (Vec3::new(0.22, 0.940, 0.030), Vec2::new(0.400, 0.340));

pub(super) fn fit(world: &Sandbox, plan: &BuildingPlan) -> Option<CompoundGrocery> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let grade = plan.resolved_storeys.as_ref()?.floor(0)?;
    region.compound_grocery(plan, grade)
}

pub(super) fn fixtures(
    fit: &CompoundGrocery,
    origin: Point,
    visible: impl Fn(Point) -> bool,
) -> impl Iterator<Item = ImportedFixture> {
    let display = match fit.kind {
        CompoundGroceryKind::Compact => "kits/models/grocer164-produce-compact.glb",
        CompoundGroceryKind::Extended => "kits/models/grocer164-produce-extended.glb",
    };
    [
        (Some(fit.receiving), "kits/models/grocer164-receiving.glb"),
        (Some(fit.checkout), "kits/models/grocer164-checkout.glb"),
        (Some(fit.sales), display),
        (fit.secondary_sales, display),
    ]
    .into_iter()
    .filter_map(move |(fixture, path)| {
        let fixture = fixture.filter(|f| visible(f.point))?;
        let base = ground(fixture.point) - ground(origin) + Vec3::Y * FLOOR;
        Some(ImportedFixture {
            path,
            pose: Transform::from_translation(base).with_rotation(facing(fixture.facing)),
        })
    })
}

// The two fitted grocer models carry a generic produce print on both
// ticket rails. A bread tray can replace that stock. Use the measured
// planes of these two models only. Attach to the stock parent, so the
// label and the last displayed unit change together on hand contact.
fn ticket_text(deck: f32, rolls: &[Transform], empty: bool) -> &'static str {
    if rolls
        .iter()
        .any(|r| (deck..deck + 0.18).contains(&r.translation.y))
    {
        "BREAD ROLLS"
    } else if empty {
        "RESTOCK"
    } else {
        "GROCERIES"
    }
}

pub(super) fn tickets(
    commands: &mut Commands,
    parent: Entity,
    fit: &CompoundGrocery,
    bin: &StockContainer,
    rolls: &[Transform],
) {
    use super::signage::{DiegeticSign, PendingDiegeticSign, SignStyle};
    if bin.at.level != 0 || !sales_display(fit, bin.at.point) {
        return;
    }
    let empty = bin.stacks.iter().all(|s| s.quantity == 0);
    let front = Quat::from_rotation_y(std::f32::consts::PI);
    let mut plate = |p: Vec3, rotation: Quat, width_m, height_m, text: &'static str, style| {
        // Set the exact dimensions of the rail, below the default minimum
        // for architectural signage. Share a bounded set of printed cards.
        let position = p + (rotation * Vec3::Z) * 0.002;
        let sign = DiegeticSign {
            position,
            rotation,
            width_m,
            height_m,
            style,
            lines: vec![text.into()],
            double_sided: false,
        };
        commands.spawn((
            Name::new(format!("Shelf ticket / {text}")),
            PendingDiegeticSign(sign),
            Transform::from_translation(position).with_rotation(rotation),
            Visibility::Inherited,
            ChildOf(parent),
        ));
    };
    let enamel = SignStyle::EnamelShopfront {
        bg: [31, 62, 56],
        ink: [244, 222, 178],
    };
    let (width, height, y, z) = match fit.kind {
        CompoundGroceryKind::Compact => (0.350, 0.076, 1.046, 0.216),
        CompoundGroceryKind::Extended => (0.379, 0.069, 1.087, 0.208),
    };
    plate(Vec3::new(0., y, z), front, width, height, "GROCERY", enamel);
    let pitch = 0.059_f32.atan2(0.043);
    let rotation = front * Quat::from_rotation_x(-pitch);
    for deck in super::retail_sales::SUPPORT_HEIGHTS {
        let text = ticket_text(deck, rolls, empty);
        let style = if text == "BREAD ROLLS" {
            enamel
        } else {
            SignStyle::PrintedCard
        };
        plate(
            Vec3::new(0., deck - 0.0085, -0.2555),
            rotation,
            0.608,
            0.074,
            text,
            style,
        );
    }
}

pub(super) fn replaces(fit: &CompoundGrocery, point: Point) -> bool {
    point == fit.receiving.point || point == fit.checkout.point || sales_display(fit, point)
}

fn sales_display(fit: &CompoundGrocery, point: Point) -> bool {
    point == fit.sales.point || fit.secondary_sales.is_some_and(|f| f.point == point)
}

pub(super) fn stock_top(fit: &CompoundGrocery, bin: &StockContainer) -> Option<FittedTop> {
    let point = bin.at.point;
    if bin.at.level != 0 {
        return None;
    }
    if point == fit.receiving.point {
        Some(FittedTop::Furniture(RECEIVING_DECK))
    } else if point == fit.checkout.point {
        Some(FittedTop::Furniture(CHECKOUT_DECK))
    } else if sales_display(fit, point) {
        Some(FittedTop::RetailSalesShelf)
    } else {
        None
    }
}

pub(super) fn grip(world: &Sandbox, before: &StockContainer, item: ItemKind) -> Option<Vec3> {
    let plan = world.active_building_plan()?;
    let fit = fit(world, plan)?;
    let top = stock_top(&fit, before)?;
    let after = world
        .stock_within_reach()
        .into_iter()
        .find(|bin| bin.at == before.at)?;
    let units = |bin: &StockContainer| {
        bin.stacks
            .iter()
            .find(|s| s.item == item)
            .map_or(0, |s| s.quantity)
    };
    let contents = if units(&after) < units(before) {
        &before.stacks
    } else {
        &after.stacks
    };
    let contact = match top {
        FittedTop::Furniture(deck) => inhabited::stock::furniture_grip(deck, contents, item),
        FittedTop::RetailSalesShelf => inhabited::stock::sales_shelf_grip(contents, item),
        _ => None,
    }?;
    Some(ground(before.at.point) - ground(world.player()) + facing(before.facing) * contact)
}

fn facing(side: u8) -> Quat {
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(side))
}

/// Links a deferred canonical CC0 v3 grocery clerk actor back to its crate-handling root entity.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct HandlingClerkActor(Entity);

pub(super) struct HandlingRig {
    id: u64,
    root: Entity,
    actor: Option<Entity>,
    deferred: bool,
    occupation: &'static str,
    interior_use: InteriorUse,
    lug: Lug,
}

struct Lug {
    root: Entity,
    apples: [Entity; 8],
}

impl Lug {
    fn spawn(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut inhabited::CharacterAssetPool,
        model: Handle<WorldAsset>,
        parent: Entity,
    ) -> Self {
        let root = commands
            .spawn((
                WorldAssetRoot(model),
                ChildOf(parent),
                Transform::IDENTITY,
                Visibility::Hidden,
            ))
            .id();
        let apples = std::array::from_fn(|index| {
            let x = (index % 4) as f32 * 0.097 - 0.1455;
            let z = if index < 4 { -0.060 } else { 0.060 };
            let mesh = pool.get_or_build_apple_mesh(120, index as u8, meshes);
            commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(assets.material.clone()),
                    Transform::from_xyz(x, 0.034, z),
                    Visibility::Inherited,
                    ChildOf(root),
                ))
                .id()
        });
        Self { root, apples }
    }

    fn project<TF: bevy::ecs::query::QueryFilter, VF: bevy::ecs::query::QueryFilter>(
        &self,
        commands: &mut Commands,
        transforms: &mut Query<&mut Transform, TF>,
        visibilities: &mut Query<&mut Visibility, VF>,
        transform: Option<Transform>,
        units: u16,
    ) {
        if let Some(transform) = transform {
            if let Ok(mut t) = transforms.get_mut(self.root) {
                *t = transform;
            } else {
                commands.entity(self.root).insert(transform);
            }
            if let Ok(mut vis) = visibilities.get_mut(self.root) {
                vis.set_if_neq(Visibility::Inherited);
            } else {
                commands.entity(self.root).insert(Visibility::Inherited);
            }
        } else if let Ok(mut vis) = visibilities.get_mut(self.root) {
            vis.set_if_neq(Visibility::Hidden);
        } else {
            commands.entity(self.root).insert(Visibility::Hidden);
        }
        for (index, &apple) in self.apples.iter().enumerate() {
            let next = if index < usize::from(units) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if let Ok(mut vis) = visibilities.get_mut(apple) {
                vis.set_if_neq(next);
            } else {
                commands.entity(apple).insert(next);
            }
        }
    }
}

fn lug_model(server: &AssetServer) -> Handle<WorldAsset> {
    server.load(GltfAssetLabel::Scene(0).from_asset("kits/models/grocer165-produce-lug.glb"))
}

#[allow(clippy::too_many_arguments)]
fn sync_deferred_clerk_actor(
    commands: &mut Commands,
    root_id: Entity,
    actor_id: u64,
    occupation: &'static str,
    interior_use: InteriorUse,
    world_pos: Vec3,
    yaw_rad: f32,
    posture: ActorPosture,
    held_prop: ActorHeldProp,
    move_speed_mps: f32,
) {
    commands.queue(move |world: &mut World| {
        if world.get_entity(root_id).is_err() {
            return;
        }
        let (dt, elapsed_s) = world
            .get_resource::<Time>()
            .map_or((1.0 / 60.0, 0.0), |t| (t.delta_secs(), t.elapsed_secs()));
        let existing = {
            let mut q = world.query::<(Entity, &HandlingClerkActor)>();
            q.iter(world)
                .find_map(|(e, tag)| (tag.0 == root_id).then_some(e))
        };
        if let Some(ent) = existing {
            let mut q = world.query::<(&mut SimCastActor, &mut Transform)>();
            if let Ok((mut actor, mut tf)) = q.get_mut(world, ent) {
                grocery_clerk::update_transit_cc0_actor(
                    &mut actor,
                    &mut tf,
                    world_pos,
                    yaw_rad,
                    posture,
                    Cc0PoseHint::None,
                    move_speed_mps,
                    held_prop,
                    dt,
                    elapsed_s,
                );
            }
            if let Some(mut vis) = world.get_mut::<Visibility>(ent) {
                vis.set_if_neq(Visibility::Inherited);
            }
            return;
        }
        if !world.contains_resource::<CharacterAssetRegistry>() {
            return;
        }
        let dna = grocery_clerk::role_dna(actor_id, occupation, interior_use);
        world.resource_scope(|world, registry: Mut<CharacterAssetRegistry>| {
            let mut cmds = world.commands();
            let ent = grocery_clerk::spawn_transit_cc0_actor(
                &mut cmds,
                &registry,
                format!("GroceryClerkCC0_{actor_id}"),
                format!("grocery_clerk_{actor_id}"),
                actor_id,
                dna,
                world_pos,
                yaw_rad,
                posture,
                Cc0PoseHint::None,
                held_prop,
                true,
                (actor_id & 31) as f32 * 0.13,
                move_speed_mps,
                Visibility::Inherited,
            );
            cmds.entity(ent).insert(HandlingClerkActor(root_id));
        });
        world.flush();
    });
}

fn despawn_deferred_clerk_actor(commands: &mut Commands, root_id: Entity) {
    commands.queue(move |world: &mut World| {
        let stale: Vec<Entity> = {
            let mut q = world.query::<(Entity, &HandlingClerkActor)>();
            q.iter(world)
                .filter_map(|(e, tag)| (tag.0 == root_id).then_some(e))
                .collect()
        };
        for ent in stale {
            if let Ok(e) = world.get_entity_mut(ent) {
                e.despawn();
            }
        }
    });
}

impl HandlingRig {
    fn spawn_deferred(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut inhabited::CharacterAssetPool,
        model: Handle<WorldAsset>,
        id: u64,
    ) -> Self {
        let root = commands
            .spawn((Transform::IDENTITY, Visibility::Hidden))
            .id();
        let lug = Lug::spawn(commands, meshes, assets, pool, model, root);
        Self {
            id,
            root,
            actor: None,
            deferred: true,
            occupation: "Grocery Clerk",
            interior_use: InteriorUse::Retail,
            lug,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn_with_registry(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut inhabited::CharacterAssetPool,
        registry: Option<&CharacterAssetRegistry>,
        model: Handle<WorldAsset>,
        id: u64,
        occupation: &'static str,
        interior_use: InteriorUse,
        initial_pos: Vec3,
        initial_yaw: f32,
        posture: ActorPosture,
        held_prop: ActorHeldProp,
        move_speed_mps: f32,
    ) -> Self {
        let root = commands
            .spawn((Transform::IDENTITY, Visibility::Hidden))
            .id();
        let lug = Lug::spawn(commands, meshes, assets, pool, model, root);
        let actor = registry.map(|reg| {
            let dna = grocery_clerk::role_dna(id, occupation, interior_use);
            grocery_clerk::spawn_transit_cc0_actor(
                commands,
                reg,
                format!("GroceryWorkerCC0_{id}"),
                format!("grocery_worker_{id}"),
                id,
                dna,
                initial_pos,
                initial_yaw,
                posture,
                Cc0PoseHint::None,
                held_prop,
                true,
                (id & 31) as f32 * 0.13,
                move_speed_mps,
                Visibility::Inherited,
            )
        });
        Self {
            id,
            root,
            actor,
            deferred: false,
            occupation,
            interior_use,
            lug,
        }
    }

    pub(super) fn despawn(self, commands: &mut Commands) {
        commands.entity(self.root).despawn();
        if let Some(actor) = self.actor {
            commands.entity(actor).despawn();
        }
        if self.deferred {
            despawn_deferred_clerk_actor(commands, self.root);
        }
    }

    fn project_deferred(
        &self,
        commands: &mut Commands,
        transforms: &mut Query<&mut Transform>,
        visibilities: &mut Query<&mut Visibility>,
        pose: CompoundGroceryHandlerPose,
        origin: Point,
        fraction: f32,
    ) {
        let moving = pose.at != pose.next;
        let distance = if moving { fraction } else { 0. };
        let position = ground_rel(pose.at, origin).lerp(ground_rel(pose.next, origin), distance)
            + Vec3::Y * FLOOR;
        let motion = ClerkMotion {
            walk_metres: pose.walked_metres as f32 + distance,
            stride: (std::f32::consts::PI * distance).sin(),
            load: handling_load(pose, fraction),
        };
        let root_pose = Transform::from_translation(position).with_rotation(facing(pose.facing));
        if let Ok(mut t) = transforms.get_mut(self.root) {
            *t = root_pose;
        } else {
            commands.entity(self.root).insert(root_pose);
        }
        if let Ok(mut vis) = visibilities.get_mut(self.root) {
            vis.set_if_neq(Visibility::Inherited);
        } else {
            commands.entity(self.root).insert(Visibility::Inherited);
        }
        let yaw_rad = grocery_clerk::cardinal_facing_yaw_rad(pose.facing);
        let (posture, held_prop, move_speed) = motion.cc0_pose(moving, false);
        sync_deferred_clerk_actor(
            commands,
            self.root,
            self.id,
            self.occupation,
            self.interior_use,
            position,
            yaw_rad,
            posture,
            held_prop,
            move_speed,
        );
        self.lug.project(
            commands,
            transforms,
            visibilities,
            motion.crate_pose(),
            pose.cargo,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn project_direct(
        &mut self,
        commands: &mut Commands,
        registry: Option<&CharacterAssetRegistry>,
        sim_actors: &mut Query<(&mut SimCastActor, &mut Transform)>,
        transforms: &mut Query<&mut Transform, Without<SimCastActor>>,
        visibilities: &mut Query<&mut Visibility>,
        position: Vec3,
        direction: u8,
        moving: bool,
        delivery_tote_when_empty: bool,
        motion: ClerkMotion,
        units: u16,
        dt: f32,
        elapsed_s: f32,
    ) {
        let root_pose = Transform::from_translation(position).with_rotation(facing(direction));
        if let Ok(mut t) = transforms.get_mut(self.root) {
            *t = root_pose;
        } else {
            commands.entity(self.root).insert(root_pose);
        }
        if let Ok(mut vis) = visibilities.get_mut(self.root) {
            vis.set_if_neq(Visibility::Inherited);
        } else {
            commands.entity(self.root).insert(Visibility::Inherited);
        }
        let yaw_rad = grocery_clerk::cardinal_facing_yaw_rad(direction);
        let (posture, held_prop, move_speed) = motion.cc0_pose(moving, delivery_tote_when_empty);
        if self.actor.is_none()
            && let Some(reg) = registry
        {
            let dna = grocery_clerk::role_dna(self.id, self.occupation, self.interior_use);
            self.actor = Some(grocery_clerk::spawn_transit_cc0_actor(
                commands,
                reg,
                format!("GroceryWorkerCC0_{}", self.id),
                format!("grocery_worker_{}", self.id),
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
        self.lug.project(
            commands,
            transforms,
            visibilities,
            motion.crate_pose(),
            units,
        );
    }
}

fn handling_load(pose: CompoundGroceryHandlerPose, fraction: f32) -> ClerkLoad {
    use CompoundGroceryTransferKind::{ToReserve, ToSales};
    use GroceryHandlingPhase::{Carrying, Handoff, Pickup, Waiting};
    if pose.cargo == 0 {
        return ClerkLoad::Empty;
    }
    let portion = (f32::from(pose.phase_elapsed) + fraction) * 0.5;
    let reserve = inhabited::stock::PRODUCE_RESERVE_UPPER_DECK;
    match (pose.phase, pose.kind) {
        (Carrying | Waiting, _) => ClerkLoad::Carry,
        (Pickup, ToReserve) => ClerkLoad::Pickup {
            deck: RECEIVING_DECK.0.y,
            reach: 0.860,
            portion,
        },
        (Pickup, ToSales) => ClerkLoad::Pickup {
            deck: reserve,
            reach: 0.920,
            portion,
        },
        (Handoff, ToReserve) => ClerkLoad::Handoff {
            deck: reserve,
            reach: 0.920,
            portion,
        },
        (Handoff, ToSales) => ClerkLoad::Handoff {
            deck: retail_sales::SUPPORT_HEIGHTS[1],
            reach: 0.945,
            portion,
        },
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_handler(
    rig: &mut Option<HandlingRig>,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    server: &AssetServer,
    pool: &mut inhabited::CharacterAssetPool,
    transforms: &mut Query<&mut Transform>,
    visibilities: &mut Query<&mut Visibility>,
    world: &Sandbox,
    shop_view: Option<(Point, Point)>,
) {
    let wanted = shop_view.and_then(|(shop, origin)| {
        world
            .compound_grocery_handler(shop)
            .map(|pose| (pose, origin))
    });
    if let Some(rig) = rig.take_if(|rig| wanted.is_none_or(|(pose, _)| pose.id != rig.id)) {
        rig.despawn(commands);
    }
    if let Some((pose, origin)) = wanted {
        let rig = rig.get_or_insert_with(|| {
            HandlingRig::spawn_deferred(commands, meshes, assets, pool, lug_model(server), pose.id)
        });
        rig.project_deferred(
            commands,
            transforms,
            visibilities,
            pose,
            origin,
            world.tick_fraction(),
        );
    }
}

pub(super) fn floor(
    out: &mut surfaces::SurfaceBatches,
    fit: &CompoundGrocery,
    room: RoomKind,
    point: Point,
    at: Vec3,
) -> bool {
    if point == fit.receiving.stand {
        let paint = out.with(Surface::ShopConcrete);
        paint.horizontal(at, Vec2::ONE, color([0.58, 0.59, 0.55], 1.));
        let rotation = facing(fit.receiving.facing);
        for x in [-0.36, 0.36] {
            for z in [-0.26, 0.26] {
                paint.oriented_box(
                    at + rotation * Vec3::new(x, 0.002, z),
                    Vec3::new(0.037, 0.003, 0.26),
                    rotation,
                    color([0.72, 0.48, 0.22], 0.92),
                );
            }
        }
        return true;
    }
    if room != RoomKind::Retail {
        return false;
    }
    let tile = out.with(Surface::Terrazzo);
    let tone = match fit.kind {
        CompoundGroceryKind::Compact => [0.72, 0.67, 0.55],
        CompoundGroceryKind::Extended => [0.78, 0.75, 0.66],
    };
    tile.horizontal(at, Vec2::ONE, color(tone, 0.80));
    let highlight = point == fit.checkout.stand
        || fit
            .cross_aisle
            .as_ref()
            .is_some_and(|aisle| aisle.contains(&point));
    for (x, z) in [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)] {
        let tint = if highlight && x * z < 0. {
            [0.58, 0.63, 0.53]
        } else {
            tone
        };
        tile.horizontal(
            at + Vec3::new(x, 0.002, z),
            Vec2::splat(0.495),
            color(tint, if x * z < 0. { 0.94 } else { 1. }),
        );
    }
    true
}

#[cfg(test)]
mod shelf_ticket_tests {
    use super::*;
    #[test]
    fn only_the_exact_display_sale_yields_to_the_players_reach() {
        use crate::{assembly_view::town_survey, explorer_figure::ShelfReach, footfall_audio::Cue};
        use sandbox_world::interaction_fx::InteractionVerb;
        let region = town_survey::region();
        let (mut world, at) = region
            .highstreet_compounds()
            .chain(region.tract_compounds())
            .find_map(|site| {
                let door = site.produce.entrance;
                let shop = region
                    .buildings_in_chunk(door.chunk())
                    .into_iter()
                    .find(|b| b.id == door)?;
                let grocery =
                    region.compound_grocery(&shop, shop.resolved_storeys.as_ref()?.floor(0)?)?;
                for display in [Some(grocery.sales), grocery.secondary_sales]
                    .into_iter()
                    .flatten()
                {
                    let w = town_survey::at(display.stand);
                    if let Some((bin, ..)) =
                        w.displayed_retail_items(None)
                            .into_iter()
                            .find(|(bin, item, ..)| {
                                bin.at.point == display.point && *item == ItemKind::Bread
                            })
                    {
                        return Some((w, bin.at));
                    }
                }
                None
            })
            .expect("stocked bread stand");
        world.economy_mut().ensure_player_account(12_000);
        let (bin, _) = world.buy_displayed_bread(Some(at)).expect("sale");
        let grip = grip(&world, &bin, ItemKind::Bread).expect("lift from the tray");
        let sale = world
            .drain_interaction_fx()
            .find(|e| e.verb == InteractionVerb::Purchase)
            .expect("receipt");
        for mut reach in [
            ShelfReach::display(
                &world,
                grip,
                &bin,
                Cue::ShelfHandling,
                Some(ItemKind::Bread),
            ),
            ShelfReach::close_pickup(&world, Transform::from_translation(grip), &bin),
        ] {
            assert!(reach.presents(sale));
            let mut other = sale;
            other.actor.0 += 1;
            assert!(!reach.presents(other));
            let mut other = sale;
            other.pos.level += 1;
            assert!(!reach.presents(other));
            let mut other = sale;
            other.item = Some(ItemKind::Milk);
            assert!(!reach.presents(other));
            let mut other = sale;
            other.tick += 1;
            assert!(!reach.presents(other));
            assert_eq!(reach.take_touch(&world), None);
        }
        let unpaid = ShelfReach::display(&world, grip, &bin, Cue::ShelfHandling, None);
        assert!(!unpaid.presents(sale));
    }

    #[test]
    fn bread_belongs_to_the_displayed_deck_until_contact() {
        let decks = super::super::retail_sales::SUPPORT_HEIGHTS;
        for (i, &deck) in decks.iter().enumerate() {
            let roll = crate::shop_bread::on_tray(Vec3::Y * deck, Vec2::new(0.32, 0.38));
            assert_eq!(ticket_text(deck, &[roll], false), "BREAD ROLLS");
            assert_eq!(ticket_text(decks[1 - i], &[roll], false), "GROCERIES");
            assert_eq!(ticket_text(deck, &[], true), "RESTOCK");
        }
    }
}
