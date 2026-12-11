//! Project loose stock and hand contacts on outdoor fixtures.
use super::*;
use crate::Expedition;
use inhabited::stock::{FittedTop, display_with_tray, furniture_grip};
use sandbox_world::stock::{ItemKind, ItemStack, StockContainer};

pub(super) const FARM_SUPPORT: (Vec3, Vec2) =
    (Vec3::new(0., 0.900, -0.076), Vec2::new(0.530, 0.320));
pub(super) const FRONTAGE_SUPPORT: (Vec3, Vec2) =
    (Vec3::new(0., 0.800, -0.120), Vec2::new(0.620, 0.320));

pub(super) struct Worktop {
    pub point: Point,
    pub path: &'static str,
    pub pose: Transform,
    pub support: (Vec3, Vec2),
}

#[derive(Component)]
pub(crate) struct Goods {
    point: Point,
    support: (Vec3, Vec2),
    snapshot: Option<StockContainer>,
    children: Vec<Entity>,
}

pub(super) fn attach(cmd: &mut Commands, parent: Entity, worktops: Vec<Worktop>) {
    if worktops.is_empty() {
        return;
    }
    cmd.queue(move |world: &mut World| {
        let Some(server) = world.get_resource::<AssetServer>().cloned() else {
            return;
        };
        for worktop in worktops {
            let model = server.load(GltfAssetLabel::Scene(0).from_asset(worktop.path));
            world.spawn((
                worktop.pose,
                Visibility::Inherited,
                ChildOf(parent),
                WorldAssetRoot(model),
                Goods {
                    point: worktop.point,
                    support: worktop.support,
                    snapshot: None,
                    children: vec![],
                },
            ));
        }
    });
}

pub(crate) fn sync(
    mut cmd: Commands,
    expedition: Res<Expedition>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut worktops: Query<(Entity, &mut Goods)>,
) {
    let world = &expedition.world;
    let hand = expedition
        .shelf_reach
        .as_ref()
        .and_then(|reach| reach.before_contact(world));
    for (parent, mut goods) in &mut worktops {
        let next = hand
            .filter(|bin| bin.at.point == goods.point && bin.at.level == 0)
            .cloned()
            .or_else(|| world.outdoor_stock(goods.point))
            .or_else(|| market_sorting(world, goods.point))
            .or_else(|| feed_intake(world, goods.point));
        if next == goods.snapshot {
            continue;
        }
        for old in goods.children.drain(..) {
            cmd.entity(old).despawn();
        }
        if let Some(bin) = &next {
            let (solid, fabric, _) = display_with_tray(
                bin,
                &assets.kit,
                None,
                false,
                false,
                None,
                Some(FittedTop::Furniture(goods.support)),
            );
            goods
                .children
                .extend(solid.spawn(&mut cmd, &mut meshes, &assets, parent));
            goods
                .children
                .extend(fabric.spawn(&mut cmd, &mut meshes, &assets, parent));
        }
        goods.snapshot = next;
    }
}

fn market_sorting(world: &Sandbox, point: Point) -> Option<StockContainer> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let (site, _) = region.market_receiving_at(point)?;
    let station = site.sort;
    if point != station.point {
        return None;
    }
    let quantity = world.market_receiving_stock(site.court)?.sorting?.quantity;
    Some(StockContainer {
        at: StoreyPosition { point, level: 0 },
        room: RoomKind::Service,
        role: PropRole::Counter,
        facing: station.facing,
        stacks: vec![ItemStack {
            item: ItemKind::Apple,
            quantity,
        }],
        display_capacity: Some(quantity),
        weight_limit: None,
        wall_mounted: false,
    })
}

fn feed_intake(world: &Sandbox, point: Point) -> Option<StockContainer> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let (site, _) = region.feed_mill_at(point)?;
    let state = world.feed_mill_stock(site.id)?;
    let (station, item, quantity) = if point == site.corn.point {
        (site.corn, ItemKind::CornGrain, state.corn)
    } else if point == site.meal.point {
        (site.meal, ItemKind::SoybeanMeal, state.meal)
    } else {
        return None;
    };
    Some(StockContainer {
        at: StoreyPosition { point, level: 0 },
        room: RoomKind::Service,
        role: PropRole::Counter,
        facing: station.facing,
        stacks: (quantity > 0)
            .then_some(ItemStack { item, quantity })
            .into_iter()
            .collect(),
        display_capacity: Some(station.capacity),
        weight_limit: None,
        wall_mounted: false,
    })
}

pub(super) fn grip(world: &Sandbox, before: &StockContainer, item: ItemKind) -> Option<Vec3> {
    if before.at.level != 0 {
        return None;
    }
    let point = before.at.point;
    let after = world.outdoor_stock(point)?;
    if item == ItemKind::PelletedFeed
        && let WorldSource::Region(region) = world.worldgen()
        && let Some((farm, _)) = region.livestock_farm_at(point)
        && farm.feed.point == point
    {
        // The intake handle is at the front-right edge of the mounted hopper.
        let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(farm.feed.facing));
        return Some(
            ground(point) - ground(world.player())
                + Vec3::Y * FLOOR
                + turn * Vec3::new(0.329, 0.594, -0.062),
        );
    }
    let support = match world.worldgen() {
        WorldSource::Region(region)
            if region.market_receiving_at(point).is_some_and(|(site, _)| {
                site.receiving.point == point || site.reserve.point == point
            }) =>
        {
            super::market_pavilion::DECK
        }
        WorldSource::Region(region)
            if region
                .market_pavilion_at(point)
                .and_then(|site| site.stall_at(point))
                .is_some_and(|stall| stall.point == point) =>
        {
            super::market_pavilion::DECK
        }
        WorldSource::Region(region)
            if region
                .feed_mill_at(point)
                .is_some_and(|(site, _)| site.finished.point == point) =>
        {
            super::feed_mill::DECK
        }
        WorldSource::Region(region)
            if region
                .farm_work_court_at(point)
                .is_some_and(|court| court.bench == point) =>
        {
            FARM_SUPPORT
        }
        WorldSource::Region(region)
            if region
                .grain_elevator_at(point)
                .is_some_and(|(site, _)| site.loadout.point == point) =>
        {
            super::grain_elevator::LOADOUT_SUPPORT
        }
        _ => FRONTAGE_SUPPORT,
    };
    let units = |bin: &StockContainer| {
        bin.stacks
            .iter()
            .find(|s| s.item == item)
            .map_or(0, |s| s.quantity)
    };
    let source = if units(&after) < units(before) {
        before
    } else {
        &after
    };
    let contact = furniture_grip(support, &source.stacks, item)?;
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(before.facing));
    let height = if support == super::feed_mill::DECK {
        FLOOR
    } else {
        PAVEMENT_HEIGHT
    };
    Some(ground(point) - ground(world.player()) + Vec3::Y * height + turn * contact)
}
