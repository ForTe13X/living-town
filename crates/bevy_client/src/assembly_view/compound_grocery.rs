//! Project the fitted receiving, storage and sales contacts without adding obstacles.
use super::*;
use sandbox_world::stock::{
    CompoundGroceryHandlerPose, CompoundGroceryTransferKind, GroceryHandlingPhase, ItemKind,
    StockContainer,
};
use worldgen::regional::{CompoundGrocery, CompoundGroceryKind};

use super::inhabited::stock::FittedTop;

#[path = "grocery_clerk.rs"]
pub(in crate::assembly_view) mod grocery_clerk;
use grocery_clerk::{Clerk, ClerkLoad, ClerkMotion};
#[path = "grocery_delivery.rs"]
pub(super) mod delivery;

const RECEIVING_DECK: (Vec3, Vec2) = (Vec3::new(0., 0.850, -0.050), Vec2::new(0.660, 0.400));
const CHECKOUT_DECK: (Vec3, Vec2) = (Vec3::new(0.22, 0.940, 0.030), Vec2::new(0.400, 0.340));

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

pub(super) struct HandlingRig {
    id: u64,
    root: Entity,
    clerk: Clerk,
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

    fn project(
        &self,
        commands: &mut Commands,
        transforms: &mut Query<&mut Transform>,
        visibilities: &mut Query<&mut Visibility>,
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

impl HandlingRig {
    fn spawn(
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
        let clerk = Clerk::attach_pooled(commands, meshes, assets, pool, root, id);
        let lug = Lug::spawn(commands, meshes, assets, pool, model, root);
        Self {
            id,
            root,
            clerk,
            lug,
        }
    }

    fn project(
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
        let position = (ground(pose.at) - ground(origin))
            .lerp(ground(pose.next) - ground(origin), distance)
            + Vec3::Y * FLOOR;
        let motion = ClerkMotion {
            walk_metres: pose.walked_metres as f32 + distance,
            stride: (std::f32::consts::PI * distance).sin(),
            load: handling_load(pose, fraction),
        };
        self.show(
            commands,
            transforms,
            visibilities,
            position,
            pose.facing,
            motion,
            pose.cargo,
        );
    }

    fn show(
        &self,
        commands: &mut Commands,
        transforms: &mut Query<&mut Transform>,
        visibilities: &mut Query<&mut Visibility>,
        position: Vec3,
        direction: u8,
        motion: ClerkMotion,
        units: u16,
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
        self.clerk.apply_poses(motion, commands, transforms);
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
        commands.entity(rig.root).despawn();
    }
    if let Some((pose, origin)) = wanted {
        let rig = rig.get_or_insert_with(|| {
            HandlingRig::spawn(commands, meshes, assets, pool, lug_model(server), pose.id)
        });
        rig.project(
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
