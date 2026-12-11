//! Project real pottery equipment, its current batch and the finite retail stock.
use super::*;
use sandbox_world::pottery::PotteryStage;
use sandbox_world::stock::{ItemKind, StockContainer};
use worldgen::PropSlot;
use worldgen::regional::{PotteryProgram, PotteryShop, VocationalSite};

#[path = "pottery/display.rs"]
mod display;

type Scene = Handle<WorldAsset>;

pub(super) fn shop<'a>(world: &'a Sandbox, plan: &BuildingPlan) -> Option<&'a PotteryShop> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region.pottery_shop(plan.id)
}

fn load(server: &AssetServer, name: &str) -> Scene {
    server.load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/{name}.glb")))
}

pub(super) struct Catalog {
    glazed: [[Scene; 3]; 4],
    green: Scene,
    clay: Scene,
    water: Scene,
    igniter: Scene,
    handbook: Scene,
    sales: display::Models,
}

impl Catalog {
    pub(super) fn load(server: &AssetServer) -> Self {
        Self {
            glazed: ["mug", "bowl", "jug", "plate"].map(|kind| {
                ["celadon", "ochre", "indigo"]
                    .map(|glaze| load(server, &format!("pottery-{kind}-{glaze}")))
            }),
            green: load(server, "pottery-mug-green"),
            clay: load(server, "pottery-clay-block"),
            water: load(server, "pottery-water-measure"),
            igniter: load(server, "pottery-igniter"),
            handbook: load(server, "pottery-handbook"),
            sales: display::Models::load(server),
        }
    }
    pub(super) fn item(&self, item: ItemKind, variation: usize) -> Option<&Scene> {
        use ItemKind::*;
        let i = match item {
            StonewareMug => 0,
            GlazedBowl => 1,
            EarthenwareJug => 2,
            CeramicPlate => 3,
            UnfiredMug => return Some(&self.green),
            Clay => return Some(&self.clay),
            WaterMeasure => return Some(&self.water),
            Igniter => return Some(&self.igniter),
            _ => return None,
        };
        Some(&self.glazed[i][variation % 3])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GoodsSurface {
    Shelf,
    Island,
    Bench,
    Sink,
    Fuel,
    Checkout,
    WetCase,
    Display(display::Plan),
}
impl GoodsSurface {
    fn place(self, index: usize, quantity: usize) -> Option<Vec3> {
        let i = index as f32;
        match self {
            Self::Shelf | Self::Island => {
                let tiers: &[u8] = if self == Self::Island {
                    &[2, 1, 0]
                } else {
                    &[2, 3, 1, 0]
                };
                let row = tiers.len() * 3;
                if index >= row * 2 {
                    return None;
                }
                let tier = tiers[index % tiers.len()];
                let col = (index % row) / tiers.len();
                let z = if quantity <= row {
                    -0.073
                } else if index < row {
                    -0.122
                } else {
                    0.122
                };
                Some(Vec3::new(
                    [0., -0.268, 0.268][col],
                    0.215 + 0.370 * f32::from(tier),
                    z,
                ))
            }
            Self::Fuel if index < 8 => Some(Vec3::new(
                ((index % 3) as f32 - 1.) * 0.163,
                0.154 + (index / 6) as f32 * 0.059,
                -0.299 + (index / 3 % 2) as f32 * 0.163,
            )),
            Self::Sink if index < 8 => Some(Vec3::new(
                if index.is_multiple_of(2) {
                    -0.385
                } else {
                    0.385
                },
                0.902,
                -0.215 + 0.133 * (i / 2.).floor(),
            )),
            Self::Checkout if index < 8 => Some(Vec3::new(
                (i % 4. - 1.5) * 0.173,
                0.887,
                -0.215 + 0.150 * (i / 4.).floor(),
            )),
            Self::WetCase | Self::Bench if index < 8 => Some(Vec3::new(
                (i % 4. - 1.5) * 0.180,
                if self == Self::WetCase { 0.896 } else { 0.863 },
                -0.202 + 0.165 * (i / 4.).floor(),
            )),
            _ => None,
        }
    }
}

/// Grip point relative to the standing player's feet for the unit just moved.
pub(crate) fn shelf_grip(world: &Sandbox, before: &StockContainer, item: ItemKind) -> Option<Vec3> {
    let building = world.active_building_plan()?;
    let shop = shop(world, building)?;
    let mut trays = Vec::new();
    stock_trays(world.seed(), shop, before.at.level, &mut trays);
    let (_, inhabited::stock::FittedTop::Pottery(GoodsSurface::Display(plan))) =
        trays.into_iter().find(|(p, _)| *p == before.at.point)?
    else {
        return None;
    };
    let after = world
        .stock_within_reach()
        .into_iter()
        .find(|s| s.at == before.at)?;
    let grip = plan.changed_grip(before.at.point, &before.stacks, &after.stacks, item)?;
    let player = world.player();
    let offset = Vec3::new(
        (before.at.point.x - player.x) as f32,
        0.,
        (before.at.point.y - player.y) as f32,
    );
    Some(offset + Quat::from_rotation_y(-FRAC_PI_2 * f32::from(before.facing)) * grip)
}

pub(super) fn stock_trays(
    seed: u64,
    shop: &PotteryShop,
    level: i8,
    trays: &mut Vec<(Point, inhabited::stock::FittedTop)>,
) {
    let mut add = |slot: PropSlot, surface| {
        trays.push((slot.point, inhabited::stock::FittedTop::Pottery(surface)))
    };
    if level == 0 {
        for &slot in &shop.wares {
            let low = shop.retail_island.contains(&slot);
            let surface = if !shop.fitted_sales_displays {
                if low {
                    GoodsSurface::Island
                } else {
                    GoodsSurface::Shelf
                }
            } else {
                let kind = if low {
                    display::Support::Island
                } else {
                    display::Support::Wall
                };
                GoodsSurface::Display(display::Plan::new(seed, shop, slot, kind))
            };
            add(slot, surface);
        }
        for &slot in shop.entrance_tables.iter().flatten() {
            add(
                slot,
                GoodsSurface::Display(display::Plan::new(
                    seed,
                    shop,
                    slot,
                    display::Support::Table,
                )),
            );
        }
        for &s in &shop.reserve {
            add(s, GoodsSurface::Shelf);
        }
        for &s in &shop.checkout_run {
            add(s, GoodsSurface::Checkout);
        }
    }
    if level == shop.level {
        add(shop.clay, GoodsSurface::Shelf);
        add(shop.rack, GoodsSurface::Shelf);
        for s in &shop.sink_run {
            add(
                *s,
                if *s == shop.sink {
                    GoodsSurface::Sink
                } else {
                    GoodsSurface::WetCase
                },
            );
        }
        for s in &shop.bench {
            add(*s, GoodsSurface::Bench);
        }
        if let Some([door, _]) = shop.kiln {
            add(door, GoodsSurface::Fuel);
        }
    }
}

pub(super) fn replaces(shop: &PotteryShop, level: i8, slot: &PropSlot) -> bool {
    (level == 0
        && (shop.checkout_run.contains(slot)
            || shop.reserve.contains(slot)
            || shop.amphora == Some(*slot)
            || shop.wares.contains(slot)
            || shop.entrance_tables.iter().flatten().any(|s| s == slot)
            || shop.checkout_plant == Some(*slot)))
        || (level == shop.level
            && (shop.wheels.iter().flatten().any(|s| s == slot)
                || shop.sink_run.contains(slot)
                || shop.bench.contains(slot)
                || shop.press == Some(*slot)
                || shop.clay == *slot
                || shop.rack == *slot
                || shop.kiln.is_some_and(|pair| pair.contains(slot))))
}

fn mount(cmd: &mut Commands, parent: Entity, mesh: &Scene, at: Transform) -> Entity {
    cmd.spawn((
        WorldAssetRoot(mesh.clone()),
        at,
        Visibility::Inherited,
        ChildOf(parent),
    ))
    .id()
}
fn facing(slot: PropSlot) -> Quat {
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing))
}

pub(super) struct Models {
    wheels: [Scene; 2],
    seats: [Scene; 2],
    bat: Scene,
    wet: Scene,
    chamber: Scene,
    door: Scene,
    kiln_return: Scene,
    heat: Scene,
    shelf: Scene,
    rack: Scene,
    sink: Scene,
    wet_case: Scene,
    bench: Scene,
    press: Scene,
    checkout: Scene,
    plant: Scene,
    samples: Scene,
    island: Scene,
    checkout_end: Scene,
    register: Scene,
    small_tree: Scene,
    amphora: Scene,
    lining: [Scene; 4],
    goods: Catalog,
}
impl Models {
    pub(super) fn catalog(&self) -> &Catalog {
        &self.goods
    }
    pub(super) fn load(server: &AssetServer) -> Self {
        let m = |n: &str| load(server, &format!("pottery-{n}"));
        Self {
            wheels: [m("kick-wheel"), m("power-wheel")],
            seats: [m("kick-seat"), m("power-seat")],
            bat: m("wheel-bat"),
            wet: m("throwing-clay"),
            chamber: m("kiln-chamber"),
            door: m("kiln-door"),
            kiln_return: m("kiln-return"),
            heat: m("kiln-heat"),
            shelf: m("retail-case"),
            rack: m("drying-rack"),
            sink: m("sink"),
            wet_case: m("wet-case"),
            bench: m("slab-bench"),
            press: m("press"),
            checkout: m("checkout"),
            plant: load(server, "gallery-ficus"),
            samples: m("glaze-board"),
            island: m("island"),
            checkout_end: m("checkout-end"),
            register: load(server, "gallery-register"),
            small_tree: load(server, "bank-trained-juniper"),
            amphora: m("storage-jar"),
            lining: [
                m("work-wall"),
                m("shop-wall"),
                m("shop-window"),
                m("shop-jamb"),
            ],
            goods: Catalog::load(server),
        }
    }
    pub(super) fn place(&self, cmd: &mut Commands, shop: &PotteryShop, view: &mut View) {
        let origin = Transform::IDENTITY;
        self.enclosure(cmd, shop, view);
        if view.level == 0 {
            if !shop.fitted_sales_displays {
                for s in &shop.wares {
                    view.fixture(
                        cmd,
                        *s,
                        if shop.retail_island.contains(s) {
                            &self.island
                        } else {
                            &self.shelf
                        },
                    );
                }
            } else {
                self.goods.sales.place(cmd, shop, view);
            }
            for &s in &shop.reserve {
                view.fixture(cmd, s, &self.rack);
            }
            for &s in &shop.checkout_run {
                let parent = view.fixture(
                    cmd,
                    s,
                    if s == shop.checkout {
                        &self.checkout
                    } else {
                        &self.checkout_end
                    },
                );
                if s == shop.checkout {
                    mount(
                        cmd,
                        parent,
                        &self.register,
                        Transform::from_xyz(0.105, 0.887, 0.084)
                            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
                    );
                }
                if shop.counter_plants.contains(&s) {
                    mount(
                        cmd,
                        parent,
                        &self.small_tree,
                        Transform::from_xyz(0., 0.887, 0.075).with_scale(Vec3::splat(0.78)),
                    );
                }
            }
            if let Some(s) = shop.amphora {
                view.fixture(cmd, s, &self.amphora);
            }
            if let Some(s) = shop.checkout_plant {
                view.fixture(cmd, s, &self.plant);
            }
            if let Some((wall, side)) = shop.sample_board {
                let (x, z) = SIDES[side as usize];
                let inside = Point::new(wall.x + x, wall.y + z);
                let parent = view.socket(
                    cmd,
                    inside,
                    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(side)),
                );
                // Keep the board with its opaque bay, including the corresponding cull normal.
                let frame = cmd
                    .spawn((
                        Transform::from_xyz(0., 0., 0.437),
                        ExteriorDetailFacing(Vec3::new(x as f32, 0., z as f32)),
                        ChildOf(parent),
                    ))
                    .id();
                mount(cmd, frame, &self.samples, origin);
            }
        }
        if view.level != shop.level {
            return;
        }
        for (i, &pair) in shop.wheels.iter().enumerate() {
            let style = usize::from(shop.program != PotteryProgram::Production || i >= 2);
            let parent = view.fixture(cmd, pair[0], &self.wheels[style]);
            view.fixture(cmd, pair[1], &self.seats[style]);
            view.machines.push(self.wheel_contents(
                cmd,
                parent,
                StoreyPosition {
                    point: pair[0].point,
                    level: view.level,
                },
                0.666,
            ));
        }
        for &s in &shop.sink_run {
            view.fixture(
                cmd,
                s,
                if s == shop.sink {
                    &self.sink
                } else {
                    &self.wet_case
                },
            );
        }
        for &s in &shop.bench {
            view.fixture(cmd, s, &self.bench);
        }
        if let Some(s) = shop.press {
            view.fixture(cmd, s, &self.press);
        }
        for s in [shop.rack, shop.clay] {
            view.fixture(cmd, s, &self.rack);
        }
        if let Some([head, body]) = shop.kiln {
            let parent = view.fixture(cmd, head, &self.chamber);
            view.fixture(cmd, body, &self.kiln_return);
            let door = mount(cmd, parent, &self.door, hinge(false));
            let heat = mount(cmd, parent, &self.heat, origin);
            cmd.spawn((
                PointLight {
                    color: Color::srgb(1., 0.29, 0.055),
                    intensity: 115.,
                    range: 3.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0., 0.840, -0.477),
                ChildOf(heat),
            ));
            let ready = mount(
                cmd,
                parent,
                &self.goods.glazed[0][0],
                Transform::from_xyz(0.03, 0.555, -0.145),
            );
            view.machines.push(Machine {
                at: StoreyPosition {
                    point: head.point,
                    level: view.level,
                },
                moving: Moving::Kiln { door, heat, ready },
                last: None,
            });
        }
    }

    pub(super) fn place_vocational(
        &self,
        cmd: &mut Commands,
        site: &VocationalSite,
        view: &mut View,
    ) {
        for wheel in &site.wheels {
            let parent = view.socket(
                cmd,
                wheel.at,
                Quat::from_rotation_y(-FRAC_PI_2 * f32::from(wheel.facing)),
            );
            view.machines.push(self.wheel_contents(
                cmd,
                parent,
                StoreyPosition {
                    point: wheel.at,
                    level: 0,
                },
                super::vocational::WHEEL_HEAD,
            ));
        }
    }

    fn wheel_contents(
        &self,
        cmd: &mut Commands,
        parent: Entity,
        at: StoreyPosition,
        height: f32,
    ) -> Machine {
        let bat = mount(cmd, parent, &self.bat, Transform::from_xyz(0., height, 0.));
        let clay = mount(cmd, bat, &self.wet, Transform::from_xyz(0., 0.055, 0.));
        let ready = mount(
            cmd,
            bat,
            &self.goods.green,
            Transform::from_xyz(0., 0.055, 0.),
        );
        Machine {
            at,
            moving: Moving::Wheel {
                bat,
                clay,
                ready,
                height,
            },
            last: None,
        }
    }
}

impl Models {
    fn enclosure(&self, cmd: &mut Commands, shop: &PotteryShop, view: &mut View) {
        let Some(floor) = view
            .plan
            .resolved_storeys
            .as_ref()
            .and_then(|p| p.floor(view.level))
        else {
            return;
        };
        let mut bays = Vec::new();
        for cell in &floor.cells {
            let FloorCellKind::Room(kind) = cell.kind else {
                continue;
            };
            if !matches!(
                kind,
                RoomKind::Retail | RoomKind::Storage | RoomKind::Workshop
            ) {
                continue;
            }
            for (side, &(x, z)) in SIDES.iter().enumerate() {
                let wall = Point::new(cell.point.x - x, cell.point.y - z);
                let outward = (side + 2) % 4;
                let public_bay = view
                    .front
                    .and_then(|f| f.bay(wall, outward))
                    .filter(|_| view.level == 0 && kind == RoomKind::Retail);
                if floor.cell(wall) == Some(FloorCellKind::Door) && public_bay == Some(0) {
                    bays.push((cell.point, side, x, z, 3));
                    continue;
                }
                if floor.cell(wall) != Some(FloorCellKind::Wall) {
                    continue;
                }
                let outside = floor.cell(Point::new(wall.x - x, wall.y - z)).is_none();
                let signed_board = view.level == 0 && shop.sample_board == Some((wall, side as u8));
                let panel = if signed_board {
                    1
                } else if public_bay.is_some() {
                    2
                } else if outside
                    && (kind == RoomKind::Retail
                        || worldgen::windows::compact_window_bay(floor, wall, outward).is_some())
                {
                    continue;
                } else {
                    usize::from(kind == RoomKind::Retail)
                };
                bays.push((cell.point, side, x, z, panel));
            }
        }
        for (inside, side, x, z, panel) in bays {
            let parent = view.socket(cmd, inside, Quat::from_rotation_y(-FRAC_PI_2 * side as f32));
            let lining = mount(cmd, parent, &self.lining[panel], Transform::IDENTITY);
            cmd.entity(lining)
                .insert(ExteriorDetailFacing(Vec3::new(x as f32, 0., z as f32)));
        }
    }
}

pub(super) struct View<'a> {
    pub(super) front: Option<&'a retail_front::Front>,
    pub(super) root: Entity,
    pub(super) origin: Point,
    pub(super) plan: &'a BuildingPlan,
    pub(super) level: i8,
    pub(super) items: &'a mut Vec<(Point, Entity)>,
    pub(super) machines: &'a mut Vec<Machine>,
}
impl View<'_> {
    fn socket(&mut self, cmd: &mut Commands, p: Point, turn: Quat) -> Entity {
        let loc = ground(p) - ground(self.origin)
            + Vec3::Y * (FLOOR + storey_elevation(self.plan.kind, self.level));
        let anchor = cmd
            .spawn((
                Transform::from_translation(loc).with_rotation(turn),
                Visibility::Hidden,
                ChildOf(self.root),
            ))
            .id();
        self.items.push((p, anchor));
        anchor
    }
    fn fixture(&mut self, cmd: &mut Commands, s: PropSlot, model: &Scene) -> Entity {
        let e = self.socket(cmd, s.point, facing(s));
        mount(cmd, e, model, Transform::IDENTITY);
        e
    }
}

fn hinge(shut: bool) -> Transform {
    Transform::from_xyz(-0.348, 0.840, -0.438).with_rotation(Quat::from_rotation_y(if shut {
        0.
    } else {
        0.79
    }))
}

enum Moving {
    Wheel {
        bat: Entity,
        clay: Entity,
        ready: Entity,
        height: f32,
    },
    Kiln {
        door: Entity,
        heat: Entity,
        ready: Entity,
    },
}
pub(super) struct Machine {
    at: StoreyPosition,
    moving: Moving,
    last: Option<PotteryStage>,
}
impl Machine {
    pub(super) fn refresh(&mut self, cmd: &mut Commands, world: &Sandbox) {
        let Some(m) = world.pottery_machine(self.at) else {
            return;
        };
        let active = m.stage == PotteryStage::Forming;
        match self.moving {
            Moving::Wheel {
                bat,
                clay,
                ready,
                height,
            } => {
                if active {
                    let ticks =
                        f32::from(m.total.saturating_sub(m.remaining)) + world.tick_fraction();
                    let turn = Quat::from_rotation_y(ticks * 4.7);
                    cmd.entity(bat)
                        .insert(Transform::from_xyz(0., height, 0.).with_rotation(turn));
                    let progress = (ticks / f32::from(m.total.max(1))).clamp(0., 1.);
                    cmd.entity(clay)
                        .insert(Transform::from_xyz(0., 0.055, 0.).with_scale(Vec3::new(
                            1. - 0.23 * progress,
                            0.33 + 0.72 * progress,
                            1. - 0.23 * progress,
                        )));
                } else if self.last != Some(m.stage) {
                    cmd.entity(bat).insert(Transform::from_xyz(0., height, 0.));
                }
                if self.last != Some(m.stage) {
                    show(cmd, clay, active);
                    show(cmd, ready, m.stage == PotteryStage::WheelReady);
                }
            }
            Moving::Kiln { door, heat, ready } if self.last != Some(m.stage) => {
                let firing = m.stage == PotteryStage::Firing;
                cmd.entity(door).insert(hinge(firing));
                show(cmd, heat, firing);
                show(cmd, ready, m.stage == PotteryStage::KilnReady);
            }
            _ => {}
        }
        self.last = Some(m.stage);
    }
}
fn show(cmd: &mut Commands, e: Entity, visible: bool) {
    cmd.entity(e).insert(if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
}

pub(super) fn goods(
    cmd: &mut Commands,
    catalog: &Catalog,
    bin: &StockContainer,
    surface: GoodsSurface,
    parent: Entity,
    assets: &ViewAssets,
    meshes: &mut Assets<Mesh>,
) {
    if let GoodsSurface::Display(plan) = surface {
        catalog.sales.stock(cmd, bin, &plan, parent, assets, meshes);
        return;
    }
    let quantity: usize = bin.stacks.iter().map(|s| usize::from(s.quantity)).sum();
    let mut other = Batch::default();
    let mut i = 0;
    for stack in &bin.stacks {
        for _ in 0..stack.quantity {
            let Some(p) = surface.place(i, quantity) else {
                break;
            };
            let sample = (bin.at.point.x.wrapping_add(bin.at.point.y) as usize).wrapping_add(i / 2);
            let art = if stack.item == ItemKind::ReferenceBook {
                Some(&catalog.handbook)
            } else {
                catalog.item(stack.item, sample)
            };
            if let Some(model) = art {
                mount(
                    cmd,
                    parent,
                    model,
                    Transform::from_translation(p)
                        .with_rotation(Quat::from_rotation_y(0.2 + (sample % 7) as f32 * 0.36)),
                );
            } else {
                inhabited::stock::item(&mut other, stack.item, p, 0.215, i);
            }
            i += 1;
        }
    }
    other.spawn(cmd, meshes, assets, parent);
}
