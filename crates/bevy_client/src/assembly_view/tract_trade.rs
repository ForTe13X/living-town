//! Finishes and fixtures for the mixed-use tract's signed storefronts.
use super::*;
use std::f32::consts::PI;
use worldgen::regional::{ShopDisplay, ShopDisplayKind, TractCompound, TractShop, TractShopKind};

#[derive(Clone, Copy)]
enum Asset {
    ProduceCounter,
    ProduceRack,
    RepairCounter,
    RepairBoard,
    LandingBench,
    ProduceIsland,
    RepairPier,
    RepairDisplay,
    MarketStall,
    WritingCabinet,
    ReceivingWall,
    HardwareCounter,
    HardwarePier,
    HardwareBench,
    HardwareCabinet,
}

#[derive(Default)]
pub(super) struct Models([Handle<WorldAsset>; 15]);

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        Self(
            [
                "tract69-produce-counter",
                "tract69-produce-rack",
                "tract69-repair-counter",
                "tract69-repair-board",
                "tract69-landing-bench",
                "highstreet70-produce-island",
                "highstreet70-stationery-pier",
                "highstreet70-repair-display",
                "highstreet71-market-stall",
                "highstreet71-writing-cabinet",
                "frontage75-receiving-wall",
                "highstreet100-hardware-counter",
                "highstreet100-hardware-pier",
                "highstreet100-hardware-bench",
                "highstreet100-hardware-cabinet",
            ]
            .map(|name| {
                server.load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/{name}.glb")))
            }),
        )
    }
}

pub(super) struct Placement {
    asset: Asset,
    position: Vec3,
    rotation: Quat,
}

impl Placement {
    pub(super) fn spawn(self, commands: &mut Commands, assets: &ViewAssets, parent: Entity) {
        let mut entity = commands.spawn((
            WorldAssetRoot(assets.tract_trade.0[self.asset as usize].clone()),
            Transform::from_translation(self.position).with_rotation(self.rotation),
            Visibility::Inherited,
            ChildOf(parent),
        ));
        if matches!(self.asset, Asset::ReceivingWall) {
            entity.insert(ExteriorDetailFacing(self.rotation * Vec3::NEG_Z));
        }
    }
}

pub(super) fn compound(world: &Sandbox, id: Point) -> Option<&TractCompound> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region.compound_for_building(id)
}

fn shop(world: &Sandbox, id: Point) -> Option<(TractShopKind, &TractShop)> {
    let compound = compound(world, id)?;
    let kind = compound.shop_kind(id)?;
    let shop = match kind {
        TractShopKind::Produce => &compound.produce,
        TractShopKind::Stationery | TractShopKind::Hardware => &compound.stationery,
    };
    Some((kind, shop))
}

fn display(world: &Sandbox, id: Point, at: Point) -> Option<ShopDisplay> {
    compound(world, id)?
        .displays
        .iter()
        .find(|display| display.shop == id && display.point == at)
        .copied()
}

fn produce_rack(kind: TractShopKind, room: RoomKind, role: PropRole) -> bool {
    kind == TractShopKind::Produce
        && room == RoomKind::Retail
        && matches!(role, PropRole::Shelf | PropRole::Table)
}

pub(super) fn replaces(
    world: &Sandbox,
    id: Point,
    floor: &FloorPlan,
    slot: &worldgen::PropSlot,
) -> bool {
    let Some((kind, shop)) = shop(world, id).filter(|_| floor.level == 0) else {
        return false;
    };
    slot.point == shop.counter
        || display(world, id, slot.point).is_some()
        || floor.cell(slot.point).is_some_and(
            |cell| matches!(cell, FloorCellKind::Room(room) if produce_rack(kind, room, slot.role)),
        )
}

pub(super) fn fixtures(
    output: &mut Vec<Placement>,
    world: &Sandbox,
    id: Point,
    floor: &FloorPlan,
    origin: Point,
    visible: impl Fn(Point) -> bool,
) {
    let Some((kind, shop)) = shop(world, id) else {
        return;
    };
    let origin = ground(origin);
    for slot in floor.props.iter().filter(|slot| visible(slot.point)) {
        if !replaces(world, id, floor, slot) {
            continue;
        }
        let fitted = display(world, id, slot.point).map(|detail| detail.kind);
        let asset = match (kind, fitted) {
            (TractShopKind::Hardware, Some(ShopDisplayKind::RepairPier)) => Asset::HardwarePier,
            (TractShopKind::Hardware, Some(ShopDisplayKind::RepairDisplay)) => Asset::HardwareBench,
            (TractShopKind::Hardware, Some(ShopDisplayKind::WritingCabinet)) => {
                Asset::HardwareCabinet
            }
            (_, Some(ShopDisplayKind::ProduceIsland)) => Asset::ProduceIsland,
            (_, Some(ShopDisplayKind::RepairPier)) => Asset::RepairPier,
            (_, Some(ShopDisplayKind::RepairDisplay)) => Asset::RepairDisplay,
            (_, Some(ShopDisplayKind::MarketStall)) => Asset::MarketStall,
            (_, Some(ShopDisplayKind::WritingCabinet)) => Asset::WritingCabinet,
            (TractShopKind::Produce, None) if slot.point == shop.counter => Asset::ProduceCounter,
            (TractShopKind::Produce, None) => Asset::ProduceRack,
            (TractShopKind::Stationery, None) => Asset::RepairCounter,
            (TractShopKind::Hardware, None) => Asset::HardwareCounter,
        };
        let position = ground(slot.point) - origin + Vec3::Y * FLOOR;
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing));
        output.push(Placement {
            asset,
            position,
            rotation,
        });
        if kind == TractShopKind::Stationery
            && slot.point == shop.counter
            && let Some((side, (dx, dy))) = SIDES.into_iter().enumerate().find(|&(_, (dx, dy))| {
                floor.cell(Point::new(slot.point.x + dx, slot.point.y + dy))
                    == Some(FloorCellKind::Wall)
            })
        {
            let face = Quat::from_rotation_y(-FRAC_PI_2 * ((side + 2) % 4) as f32);
            output.push(Placement {
                asset: Asset::RepairBoard,
                position: position + Vec3::new(dx as f32 * 0.40, 1.17, dy as f32 * 0.40),
                rotation: face,
            });
        }
    }
}

pub(super) fn stock_top(
    world: &Sandbox,
    id: Point,
    bin: &sandbox_world::stock::StockContainer,
) -> Option<inhabited::stock::FittedTop> {
    use inhabited::stock::FittedTop;
    let (kind, shop) = shop(world, id).filter(|_| bin.at.level == 0)?;
    if let Some(signed) = display(world, id, bin.at.point) {
        return Some(FittedTop::ShopDisplay(signed.kind));
    }
    if bin.at.point == shop.counter {
        let (height, x, width) = match kind {
            TractShopKind::Produce => (0.940, 0.22, 0.40),
            TractShopKind::Stationery | TractShopKind::Hardware => (0.890, 0.21, 0.34),
        };
        return Some(FittedTop::Furniture((
            Vec3::new(x, height, 0.03),
            Vec2::new(width, 0.34),
        )));
    }
    produce_rack(kind, bin.room, bin.role).then_some(FittedTop::ProduceCrates)
}

pub(super) fn shelf_grip(
    world: &Sandbox,
    before: &sandbox_world::stock::StockContainer,
    item: sandbox_world::stock::ItemKind,
) -> Option<Vec3> {
    use inhabited::stock::FittedTop;
    let id = world.active_building_plan()?.id;
    let support = stock_top(world, id, before)?;
    let hardware = world.tract_shop_kind(id) == Some(TractShopKind::Hardware);
    if !(matches!(support, FittedTop::ShopDisplay(_))
        || hardware && matches!(support, FittedTop::Furniture(_)))
    {
        return None;
    }
    let after = world
        .stock_within_reach()
        .into_iter()
        .find(|bin| bin.at == before.at)?;
    let units = |bin: &sandbox_world::stock::StockContainer| {
        bin.stacks
            .iter()
            .find(|stack| stack.item == item)
            .map_or(0, |s| s.quantity)
    };
    let source = if units(&after) < units(before) {
        before
    } else {
        &after
    };
    let grip = match support {
        FittedTop::ShopDisplay(kind) => {
            inhabited::stock::shop_display_grip(kind, &source.stacks, item)
        }
        FittedTop::Furniture(top) => inhabited::stock::furniture_grip(top, &source.stacks, item),
        _ => None,
    }?;
    let player = world.player();
    let offset = ground(before.at.point) - ground(player);
    Some(offset + Quat::from_rotation_y(-FRAC_PI_2 * f32::from(before.facing)) * grip)
}

pub(super) fn shop_floor(
    surfaces: &mut surfaces::SurfaceBatches,
    point: Point,
    at: Vec3,
    room: RoomKind,
    kind: TractShopKind,
) {
    let (tint, finish) = match (kind, room) {
        (TractShopKind::Produce, RoomKind::Retail) => ([0.74, 0.66, 0.50], Surface::Terrazzo),
        (TractShopKind::Stationery, RoomKind::Retail) => ([0.59, 0.47, 0.34], Surface::UpperBoards),
        (TractShopKind::Hardware, RoomKind::Retail) => ([0.57, 0.60, 0.56], Surface::ShopConcrete),
        _ => ([0.53, 0.54, 0.51], Surface::ShopConcrete),
    };
    let phase = if (point.x ^ point.y) & 1 == 0 {
        1.
    } else {
        0.97
    };
    surfaces
        .with(finish)
        .horizontal(at, Vec2::ONE, color(tint, phase));
}

pub(super) fn public_finish(
    site: &TractCompound,
    point: Point,
    seed: u64,
) -> Option<(Surface, Tint)> {
    site.highstreet_frontage?;
    let (surface, tint) = if site
        .side_receiving
        .as_ref()
        .is_some_and(|access| access.paved(point))
    {
        (Surface::ShopConcrete, [0.55, 0.56, 0.52])
    } else if site.covered_landing.binary_search(&point).is_ok() {
        (Surface::Brick, [0.78, 0.70, 0.61])
    } else if site.public_approach.binary_search(&point).is_ok() {
        (Surface::Concrete, [0.66, 0.65, 0.60])
    } else if site.service_lane.binary_search(&point).is_ok()
        || site.receiving_apron.binary_search(&point).is_ok()
    {
        (Surface::ShopConcrete, [0.52, 0.55, 0.54])
    } else {
        return None;
    };
    let variation = 0.97 + 0.060 * unit(visual_sample(seed, point));
    Some((surface, color(tint, variation)))
}

pub(super) fn sheltered_front(
    output: &mut BuildingGeometry,
    c: &TractCompound,
    coord: ChunkCoord,
    lod: Lod,
) {
    let origin = ground(coord.origin());
    let [dx, dy] = c.forward;
    let inward = Vec3::new(dx as f32, 0., dy as f32);
    let side = SIDES
        .iter()
        .position(|&(x, y)| (x, y) == (-dx, -dy))
        .expect("cardinal compound");
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
    let beam = color([0.22, 0.27, 0.25], 0.91);
    let deck = color([0.37, 0.42, 0.38], 0.86);
    for point in c
        .covered_landing
        .iter()
        .copied()
        .filter(|p| p.chunk() == coord)
    {
        let at = ground(point) - origin + Vec3::Y * FLOOR;
        output
            .exterior
            .ground
            .surface_top(at + Vec3::Y * 2.49, Vec2::ONE, deck, Surface::Sheet);
        if !c
            .covered_landing
            .contains(&Point::new(point.x - dx, point.y - dy))
        {
            output.exterior.ground.oriented_box(
                at + Vec3::Y * 2.44 - inward * 0.46,
                Vec3::new(1., 0.11, 0.10),
                rotation,
                beam,
            );
        }
    }
    for point in c.canopy_posts.into_iter().filter(|p| p.chunk() == coord) {
        let at = ground(point) - origin + Vec3::Y * FLOOR;
        output.exterior.ground.oriented_box(
            at + Vec3::Y * 1.24,
            Vec3::new(0.12, 2.48, 0.12),
            rotation,
            beam,
        );
        output
            .exterior
            .ground
            .box_at(at + Vec3::Y * 0.06, Vec3::new(0.23, 0.12, 0.23), beam);
    }
    if lod != Lod::Far {
        // The two posts are outside the public aisle. The signed bench socket
        // stays behind a post and shares no square with the public route.
        if let Some(bench) = c.bench.filter(|p| p.chunk() == coord) {
            output.trade_exterior.push(Placement {
                asset: Asset::LandingBench,
                position: ground(bench) - origin + Vec3::Y * FLOOR,
                rotation,
            });
        }
    }
}

pub(super) fn receiving_fixture(
    output: &mut Vec<Placement>,
    c: &TractCompound,
    plan: &BuildingPlan,
    coord: ChunkCoord,
    lod: Lod,
) {
    let Some(access) = &c.side_receiving else {
        return;
    };
    let owner = if access.receiving_door == c.produce.receiving {
        c.produce.entrance
    } else {
        c.stationery.entrance
    };
    if plan.id != owner || access.marker_wall.chunk() != coord || lod == Lod::Far {
        return;
    }
    let [dx, dy] = c.forward;
    let rear = Vec3::new(dx as f32, 0.0, dy as f32);
    let rotation = if dy < 0 {
        Quat::IDENTITY
    } else {
        Quat::from_rotation_y(PI)
    };
    output.push(Placement {
        asset: Asset::ReceivingWall,
        position: ground(access.marker_wall) - ground(coord.origin())
            + rear * 0.501
            + Vec3::Y * FLOOR,
        rotation,
    });
}

pub(super) fn side_receiving_marks(
    output: &mut Batch,
    c: &TractCompound,
    coord: ChunkCoord,
    lod: Lod,
    has_grocery_court: bool,
) {
    if lod == Lod::Far {
        return;
    }
    let origin = ground(coord.origin());
    if let Some(hardware) = &c.hardware {
        let min = hardware.loading_min;
        let max = hardware.loading_max;
        let coat = color([0.85, 0.58, 0.16], 0.93);
        for x in min.x..max.x {
            for y in min.y..max.y {
                let point = Point::new(x, y);
                if point.chunk() != coord {
                    continue;
                }
                let at = ground(point) - origin + Vec3::Y * (PAVEMENT_HEIGHT + 0.008);
                for (offset, edge) in [(-0.44, x == min.x), (0.44, x == max.x - 1)] {
                    if edge {
                        output.horizontal(at + Vec3::X * offset, Vec2::new(0.073, 1.0), coat);
                    }
                }
                for (offset, edge) in [(-0.44, y == min.y), (0.44, y == max.y - 1)] {
                    if edge {
                        output.horizontal(at + Vec3::Z * offset, Vec2::new(1.0, 0.073), coat);
                    }
                }
            }
        }
    }
    let Some(access) = c.side_receiving.as_ref().filter(|_| !has_grocery_court) else {
        return;
    };
    let paint = color([0.60, 0.49, 0.27], 0.88);
    let reserve = (access.apron.x - access.sidewalk.x).signum();
    for &point in access.connector().iter().filter(|p| p.chunk() == coord) {
        let z = point.y - access.apron.y;
        if z == 0 {
            continue;
        }
        let at = ground(point) - origin + Vec3::Y * (PAVEMENT_HEIGHT + 0.006);
        output.horizontal(
            at + Vec3::Z * (z as f32 * 0.36),
            Vec2::new(1.0, 0.067),
            paint,
        );
        if point.x == access.sidewalk.x + reserve {
            output.horizontal(
                at + Vec3::X * (-0.32 * reserve as f32),
                Vec2::new(0.073, 0.62),
                paint,
            );
        }
    }
}

pub(super) fn upper_shell(
    out: &mut ExteriorLevels,
    plan: &BuildingPlan,
    facade: &RegionalFacade,
    coord: ChunkCoord,
    lod: Lod,
) {
    let Some(stack) = plan.resolved_storeys.as_deref() else {
        return;
    };
    let origin = ground(coord.origin());
    let height = facade.storey_height;
    let skin = color(facade.skin, 0.97);
    let fascia = mix_color(facade.skin, [0.29, 0.31, 0.29], 0.52);
    let roof = color([0.37, 0.38, 0.35], 0.87);
    for floor in stack.floors.iter().filter(|f| f.level > 0) {
        let level = floor.level as u8;
        let above = stack.floor(floor.level + 1);
        let base_y = FLOOR + height * f32::from(level);
        for cell in floor.cells.iter().filter(|c| c.point.chunk() == coord) {
            let p = cell.point;
            let base = ground(p) - origin + Vec3::Y * base_y;
            let cap = above.is_none_or(|next| next.cell(p).is_none());
            if cap {
                out.at(level + 1).surface_top(
                    base + Vec3::Y * height,
                    Vec2::ONE,
                    roof,
                    Surface::Felt,
                );
            }
            for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
                if floor.cell(Point::new(p.x + dx, p.y + dy)).is_some() {
                    continue;
                }
                let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
                let face = FacadeFace { base, rotation };
                let wall = out.at(level);
                if !facade
                    .upper_front
                    .draw(wall, &face, p, (floor.level, side, 0.), facade, lod)
                {
                    face.wall_finish(wall, 0., height, skin, facade.finish);
                }
                let street_band = facade
                    .highstreet
                    .as_ref()
                    .and_then(|elevation| {
                        elevation.bay(
                            StoreyPosition {
                                point: p,
                                level: floor.level,
                            },
                            [dx, dy],
                        )
                    })
                    .is_some_and(|bay| {
                        matches!(
                            bay.side,
                            worldgen::regional::HighStreetFacadeSide::Public
                                | worldgen::regional::HighStreetFacadeSide::Side
                        )
                    });
                let band = if street_band {
                    mix_color(facade.skin, [0.65, 0.57, 0.44], 0.72)
                } else {
                    fascia
                };
                face.panel(wall, Vec3::new(0., 0.07, -0.506), Vec2::new(1., 0.13), band);
                if street_band && lod != Lod::Far {
                    face.panel(
                        wall,
                        Vec3::new(0.0, 0.145, -0.532),
                        Vec2::new(1.0, 0.035),
                        color([0.71, 0.65, 0.54], 0.97),
                    );
                }
                if cap {
                    let roof = out.at(level + 1);
                    face.panel(
                        roof,
                        Vec3::new(0., height + 0.04, -0.492),
                        Vec2::new(1., 0.12),
                        fascia,
                    );
                    if street_band && lod != Lod::Far {
                        fenestration::cornice(roof, &face, height, band);
                    }
                }
            }
        }
    }
}
