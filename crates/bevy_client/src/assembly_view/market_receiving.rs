//! Market unloading, preparation and chilled storage at their signed contacts.
use super::compound_grocery::grocery_clerk;
use super::*;
use crate::{
    Expedition,
    character_cast::{CharacterAssetRegistry, SimCastActor},
};
use sandbox_world::stock::{ItemKind, MarketVehiclePose};
use worldgen::regional::{MarketReceiving, MarketReceivingKind, MarketReceivingTile};

const EAVE: f32 = 2.90;
const PLINTH: f32 = 0.56;
const CREAM: [f32; 3] = [0.79, 0.79, 0.70];
const GREEN: [f32; 3] = [0.24, 0.40, 0.34];
const BLUE: [f32; 3] = [0.55, 0.70, 0.71];

pub(super) struct Models(AssetServer);

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        Self(server.clone())
    }

    #[cfg(test)]
    pub(super) fn test_assets() -> Self {
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        Self::load(app.world().resource::<AssetServer>())
    }

    fn scene(&self, path: &'static str) -> WorldAssetRoot {
        WorldAssetRoot(self.0.load(GltfAssetLabel::Scene(0).from_asset(path)))
    }
}

pub(super) struct ChunkReceiving<'a> {
    coord: ChunkCoord,
    sites: Vec<&'a MarketReceiving>,
}

impl<'a> ChunkReceiving<'a> {
    pub(super) fn new(world: &'a Sandbox, coord: ChunkCoord) -> Self {
        let sites = match world.worldgen() {
            WorldSource::Region(region) => region.market_receivers_in_chunk(coord).collect(),
            WorldSource::Expedition(_) => Vec::new(),
        };
        Self { coord, sites }
    }

    pub(super) fn draw_tile(
        &self,
        geom: &mut ChunkGeometry,
        point: Point,
        lod: Lod,
        seed: u64,
    ) -> bool {
        use MarketReceivingTile::*;
        let Some((site, role)) = self
            .sites
            .iter()
            .find_map(|s| s.tile(point).map(|role| (*s, role)))
        else {
            return false;
        };
        let base = ground(point) - ground(self.coord.origin());
        let deck = base + Vec3::Y * PAVEMENT_HEIGHT;
        match role {
            Vehicle => {
                bay_mark(&mut geom.decor, site, point, base, lod);
                return false;
            }
            Crossing => {
                if lod != Lod::Far {
                    for x in [-0.28, 0., 0.28] {
                        geom.decor.horizontal(
                            deck + Vec3::new(x, 0.024, 0.),
                            Vec2::new(0.11, 0.96),
                            color(CREAM, 1.06),
                        );
                    }
                }
                return false;
            }
            _ => {}
        }
        let (finish, tint) = match role {
            Ground => (Surface::FrontageBroomConcrete, [0.62, 0.62, 0.56]),
            Walk => (Surface::ParkSetts, [0.62, 0.63, 0.56]),
            ColdFloor | Reserve if site.cooler_door.is_some() => (Surface::ShopConcrete, BLUE),
            Sort | Receiving => (Surface::ShopConcrete, [0.73, 0.74, 0.68]),
            _ => (Surface::ShopConcrete, [0.64, 0.66, 0.62]),
        };
        let shade = 0.96 + unit(visual_sample(seed, point)) * 0.07;
        let ground = if geom.habitat_trees {
            geom.ground_surfaces.with(finish)
        } else {
            &mut geom.ground
        };
        ground.horizontal(deck, Vec2::ONE, color(tint, shade));
        if let Some((station, path)) = match role {
            Receiving => Some((site.receiving, "kits/models/market162-receiving.glb")),
            Sort => Some((site.sort, "kits/models/market162-sorting.glb")),
            Reserve => Some((site.reserve, "kits/models/market162-cold-shelf.glb")),
            _ => None,
        } {
            let turn = facing(station.facing);
            if lod == Lod::Far {
                geom.decor.surface_oriented_box(
                    deck + Vec3::Y * 0.41,
                    Vec3::new(0.92, 0.82, 0.68),
                    turn,
                    color(tint, 0.66),
                    Surface::Concrete,
                );
            } else {
                geom.outdoor_stock.push(outdoor_worktop::Worktop {
                    point,
                    path,
                    pose: Transform::from_translation(deck).with_rotation(turn),
                    support: market_pavilion::DECK,
                });
            }
        }
        if role == StaffWash
            && let Some(wash) = site.staff_wash
        {
            let turn = facing(wash.facing);
            if lod == Lod::Far {
                geom.decor.surface_oriented_box(
                    deck + Vec3::Y * 0.58,
                    Vec3::new(0.79, 1.16, 0.63),
                    turn,
                    color(BLUE, 0.82),
                    Surface::Concrete,
                );
            } else {
                geom.outdoor_imports.push(ImportedFixture {
                    path: "kits/models/market163-staff-wash.glb",
                    pose: Transform::from_translation(deck).with_rotation(turn),
                });
            }
        }
        true
    }

    pub(super) fn attach(
        &self,
        world: &Sandbox,
        (commands, meshes, assets, root): (&mut Commands, &mut Assets<Mesh>, &ViewAssets, Entity),
        lod: Lod,
    ) {
        let origin = self.coord.origin();
        for site in self
            .sites
            .iter()
            .copied()
            .filter(|s| s.dock_door.chunk() == self.coord)
        {
            let cover = market_pavilion::RoofCover::new(site.min, site.max);
            let visible = cover.visibility(world);
            let mut base = Batch::default();
            let mut cutaway = Batch::default();
            shell(
                site,
                origin,
                &mut base,
                &mut cutaway,
                assets.live.is_some(),
                lod,
            );
            base.spawn(commands, meshes, assets, root);
            let finishes = cutaway.extract_surfaces();
            finishes.spawn(
                commands,
                meshes,
                assets,
                root,
                origin,
                |commands, entity, _| {
                    commands.entity(entity).insert((cover, visible));
                },
            );
            if let Some(entity) = cutaway.spawn(commands, meshes, assets, root) {
                commands.entity(entity).insert((cover, visible));
            }
            attach_vehicles(
                commands,
                meshes,
                assets,
                root,
                site.court,
                origin,
                world.market_porter_id(site.court),
            );
        }
    }
}

fn facing(facing: u8) -> Quat {
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing))
}

fn bay_mark(mesh: &mut Batch, site: &MarketReceiving, point: Point, at: Vec3, lod: Lod) {
    if lod == Lod::Far {
        return;
    }
    let colour = color([0.92, 0.70, 0.32], 0.99);
    for direction in [-1, 1] {
        let dx = Point::new(point.x + direction, point.y);
        if site.tile(dx) != Some(MarketReceivingTile::Vehicle) {
            mesh.horizontal(
                at + Vec3::new(direction as f32 * 0.44, 0.013, 0.),
                Vec2::new(0.073, 1.0),
                colour,
            );
        }
        let dy = Point::new(point.x, point.y + direction);
        if site.tile(dy) != Some(MarketReceivingTile::Vehicle) {
            mesh.horizontal(
                at + Vec3::new(0., 0.013, direction as f32 * 0.44),
                Vec2::new(0.88, 0.073),
                colour,
            );
        }
    }
}

fn shell(
    site: &MarketReceiving,
    origin: Point,
    base: &mut Batch,
    upper: &mut Batch,
    detailed: bool,
    lod: Lod,
) {
    use MarketReceivingTile::*;
    let height = match site.kind {
        MarketReceivingKind::Compact => 0.64,
        MarketReceivingKind::Extended => 0.80,
    };
    let at = |p| ground(p) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    for (square, role) in site.tiles() {
        if role == Wall {
            let left_or_right = square.x == site.min.x || square.x + 1 == site.max.x;
            let end = square.y == site.min.y || square.y + 1 == site.max.y;
            if end {
                let low = if square.x == site.min.x { -0.11 } else { -0.50 };
                let high = if square.x + 1 == site.max.x {
                    0.11
                } else {
                    0.50
                };
                wall(
                    base,
                    upper,
                    WallPanel::new(
                        at(square),
                        Quat::from_rotation_y(FRAC_PI_2),
                        low,
                        high,
                        false,
                    ),
                    detailed,
                );
            }
            if left_or_right || !end {
                let cold = !left_or_right;
                let side_end = |offset| {
                    if cold && offset == 1 {
                        0.89
                    } else if offset == 0 {
                        0.11
                    } else {
                        0.50
                    }
                };
                let low = -side_end(square.y - site.min.y);
                let high = side_end(site.max.y - 1 - square.y);
                wall(
                    base,
                    upper,
                    WallPanel::new(at(square), Quat::IDENTITY, low, high, cold),
                    detailed,
                );
            }
        } else if role == Door {
            doorway(upper, at(square), site, square, lod);
        }
    }
    let lo = at(site.min) - Vec3::new(0.18, 0., 0.18);
    let hi = at(Point::new(site.max.x - 1, site.max.y - 1)) + Vec3::new(0.18, 0., 0.18);
    let ridge_z = lo.z.midpoint(hi.z);
    let y = lo.y + EAVE;
    let pitch = [
        [
            Vec3::new(lo.x, y, lo.z),
            Vec3::new(lo.x, y + height, ridge_z),
            Vec3::new(hi.x, y + height, ridge_z),
            Vec3::new(hi.x, y, lo.z),
        ],
        [
            Vec3::new(lo.x, y + height, ridge_z),
            Vec3::new(lo.x, y, hi.z),
            Vec3::new(hi.x, y, hi.z),
            Vec3::new(hi.x, y + height, ridge_z),
        ],
    ];
    let painted = color(GREEN, 0.96);
    for face in pitch {
        if detailed {
            upper.surface_face(face, painted, Surface::Sheet);
        } else {
            upper.face(face, painted);
        }
        upper.face([face[3], face[2], face[1], face[0]], color(GREEN, 0.79));
    }
    let length = hi.x - lo.x;
    let center = lo.x.midpoint(hi.x);
    upper.surface_box(
        Vec3::new(center, y + height + 0.02, ridge_z),
        Vec3::new(length, 0.059, 0.137),
        color(CREAM, 0.86),
        Surface::UpperLimewash,
    );
    for z in [lo.z, hi.z] {
        upper.surface_box(
            Vec3::new(center, y - 0.08, z),
            Vec3::new(length, 0.15, 0.12),
            painted,
            Surface::Concrete,
        );
    }
    for (x, normal) in [(lo.x + 0.18, false), (hi.x - 0.18, true)] {
        let west = Vec3::new(x, y - 0.15, lo.z + 0.18);
        let east = Vec3::new(x, y - 0.15, hi.z - 0.18);
        let top = Vec3::new(x, y + height, ridge_z);
        let face = if normal {
            [east, west, top, top]
        } else {
            [west, east, top, top]
        };
        upper.face(face, color(CREAM, 0.96));
    }
}

// The wall runs parallel to its local Z axis. End walls are rotated at their
// actual signed tiles and terminate on the side-wall centerline.
struct WallPanel {
    at: Vec3,
    turn: Quat,
    length: f32,
    cold: bool,
}

impl WallPanel {
    fn new(at: Vec3, turn: Quat, low: f32, high: f32, cold: bool) -> Self {
        Self {
            at: at + turn * Vec3::Z * low.midpoint(high),
            turn,
            length: high - low,
            cold,
        }
    }
}

fn wall(base: &mut Batch, upper: &mut Batch, panel: WallPanel, detailed: bool) {
    let WallPanel {
        at,
        turn,
        length,
        cold,
    } = panel;
    let band = if cold { BLUE } else { CREAM };
    let masonry = if cold {
        [0.58, 0.64, 0.65]
    } else {
        [0.48, 0.45, 0.38]
    };
    base.surface_oriented_box(
        at + Vec3::Y * (PLINTH * 0.5),
        Vec3::new(0.22, PLINTH, length),
        turn,
        color(masonry, 0.95),
        Surface::Brick,
    );
    upper.surface_oriented_box(
        at + Vec3::Y * ((PLINTH + EAVE) * 0.5),
        Vec3::new(0.18, EAVE - PLINTH, length),
        turn,
        color(band, 0.91),
        Surface::Concrete,
    );
    for side in [-1., 1.] {
        let p = |y, z| at + turn * Vec3::new(side * 0.091, y, z * side * length);
        if detailed {
            upper.surface_face(
                [p(PLINTH, 0.5), p(PLINTH, -0.5), p(EAVE, -0.5), p(EAVE, 0.5)],
                color(band, 1.0),
                if cold {
                    Surface::ClinicalSheet
                } else {
                    Surface::Siding
                },
            );
        }
        for y in [PLINTH + 0.02, EAVE - 0.07] {
            upper.surface_oriented_box(
                at + turn * Vec3::new(side * 0.106, y, 0.),
                Vec3::new(0.05, 0.09, length),
                turn,
                color(GREEN, 0.87),
                Surface::Concrete,
            );
        }
    }
}

fn doorway(mesh: &mut Batch, at: Vec3, site: &MarketReceiving, square: Point, lod: Lod) {
    let trim = if site.cooler_door == Some(square) {
        BLUE
    } else {
        GREEN
    };
    for z in [-0.47, 0.47] {
        mesh.surface_box(
            at + Vec3::new(0., 1.12, z),
            Vec3::new(0.23, 2.24, 0.075),
            color(trim, 0.84),
            Surface::Concrete,
        );
    }
    mesh.surface_box(
        at + Vec3::Y * 2.28,
        Vec3::new(0.23, 0.20, 1.0),
        color(trim, 0.94),
        Surface::Concrete,
    );
    mesh.surface_box(
        at + Vec3::Y * ((2.38 + EAVE) * 0.5),
        Vec3::new(0.18, EAVE - 2.38, 1.0),
        color(CREAM, 0.88),
        Surface::UpperLimewash,
    );
    if site.cooler_door == Some(square) {
        let edge = if site.cart_door.x > square.x { -1. } else { 1. };
        let panel = at + Vec3::new(edge * 0.13, 1.16, 1.02);
        mesh.surface_box(
            panel,
            Vec3::new(0.12, 2.27, 1.04),
            color(BLUE, 0.96),
            Surface::Concrete,
        );
        mesh.surface_box(
            panel + Vec3::new(edge * 0.071, 0.05, -0.39),
            Vec3::new(0.056, 0.24, 0.045),
            color(GREEN, 0.82),
            Surface::Concrete,
        );
        mesh.surface_box(
            at + Vec3::new(edge * 0.12, 2.39, 0.52),
            Vec3::new(0.16, 0.08, 2.1),
            color(GREEN, 0.92),
            Surface::Concrete,
        );
    }

    if lod != Lod::Far && square == site.dock_door {
        let outside_west = square.x == site.min.x;
        let out = if outside_west { -1. } else { 1. };
        let turn = Quat::from_rotation_y(-out * FRAC_PI_2);
        let face = FacadeFace {
            base: at + Vec3::new(out * 0.15, 2.57, 0.),
            rotation: turn,
        };
        mesh.surface_oriented_box(
            face.base,
            Vec3::new(1.20, 0.32, 0.08),
            turn,
            color(GREEN, 0.91),
            Surface::Concrete,
        );
        work_block::lettering::letters(
            mesh,
            &face,
            "PRODUCE",
            Vec3::new(0., 0., -0.041),
            0.17,
            CREAM,
        );
    }
}

#[derive(Component)]
pub(crate) struct MovingLoad {
    site: Point,
    origin: Point,
    kind: MovingKind,
}

enum MovingKind {
    Van,
    Cart(CartCargo),
}

struct CartCargo {
    crates: [Entity; 2],
    fruit: [Option<Entity>; 8],
    rig: Option<CartRig>,
}

struct CartRig {
    deck: Entity,
    worker: market_porter::Porter,
}

fn attach_vehicles(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    parent: Entity,
    site: Point,
    origin: Point,
    porter: Option<u64>,
) {
    let models = &assets.market_receiving;
    commands.spawn((
        MovingLoad {
            site,
            origin,
            kind: MovingKind::Van,
        },
        models.scene("kits/models/street-cargo-van.glb"),
        ChildOf(parent),
        Visibility::Hidden,
        // The base model is 2.274 by 4.970 m. The signed curb fits 1.9 by 4.5 m.
        Transform::from_scale(Vec3::new(0.83, 0.94, 0.90)),
    ));
    let cart = commands
        .spawn((ChildOf(parent), Transform::IDENTITY, Visibility::Hidden))
        .id();
    let model = models.scene("kits/models/market162-handcart.glb");
    let rig = porter.map(|appearance| {
        let deck = commands
            .spawn((ChildOf(cart), Transform::IDENTITY, Visibility::Inherited))
            .id();
        let worker = market_porter::Porter::new(appearance);
        CartRig { deck, worker }
    });
    let deck = rig.as_ref().map_or(cart, |rig| rig.deck);
    commands.entity(deck).insert(model);
    let crates = [0., 0.246].map(|height| {
        commands
            .spawn((
                models.scene("kits/models/market162-produce-crate.glb"),
                ChildOf(deck),
                Transform::from_xyz(0., 0.080 + height, -0.182),
                Visibility::Hidden,
            ))
            .id()
    });
    let fruit = std::array::from_fn(|index| {
        let mut item = Batch::default();
        let side = if index % 2 == 0 { -0.090 } else { 0.090 };
        let row = if index % 4 < 2 { -0.069 } else { 0.069 };
        inhabited::stock::item(
            &mut item,
            ItemKind::Apple,
            Vec3::new(side, 0.157, row),
            0.151,
            index,
        );
        let child = item.spawn(commands, meshes, assets, crates[index / 4]);
        if let Some(child) = child {
            commands.entity(child).insert(Visibility::Hidden);
        }
        child
    });
    commands.entity(cart).insert(MovingLoad {
        site,
        origin,
        kind: MovingKind::Cart(CartCargo { crates, fruit, rig }),
    });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<Expedition>,
    registry: Option<Res<CharacterAssetRegistry>>,
    time: Res<Time>,
    mut moving: Query<
        (Entity, &mut MovingLoad, &mut Transform, &mut Visibility),
        Without<SimCastActor>,
    >,
    mut cargo: Query<&mut Visibility, (Without<MovingLoad>, Without<SimCastActor>)>,
    mut motion_parts: Query<&mut Transform, (Without<MovingLoad>, Without<SimCastActor>)>,
    mut sim_actors: Query<
        (&mut SimCastActor, &mut Transform, &mut Visibility),
        Without<MovingLoad>,
    >,
) {
    let world = &expedition.world;
    let fraction = world.tick_fraction();
    let render_origin = expedition.render_origin;
    let dt = time.delta_secs();
    let elapsed_s = time.elapsed_secs();
    for (cart_ent, mut load, mut transform, mut visibility) in &mut moving {
        let site = load.site;
        let load_origin = load.origin;
        let state = world.market_receiving_stock(site);
        let (pose, height, nose) = match &load.kind {
            MovingKind::Van => (
                state.and_then(|stock| stock.truck),
                0.,
                Quat::from_rotation_y(2. * FRAC_PI_2),
            ),
            MovingKind::Cart(_) => (
                state.and_then(|stock| stock.cart),
                PAVEMENT_HEIGHT,
                Quat::IDENTITY,
            ),
        };
        let Some(MarketVehiclePose {
            at,
            next,
            facing: heading,
            cargo: cargo_units,
            ..
        }) = pose
        else {
            visibility.set_if_neq(Visibility::Hidden);
            if let MovingKind::Cart(cart) = &load.kind
                && let Some(rig) = &cart.rig
                && let Some(actor_ent) = rig.worker.actor
                && let Ok((_, _, mut actor_vis)) = sim_actors.get_mut(actor_ent)
            {
                actor_vis.set_if_neq(Visibility::Hidden);
            }
            continue;
        };
        let origin = ground(load_origin);
        let cart_rot = facing(heading) * nose;
        transform.translation =
            (ground(at) - origin).lerp(ground(next) - origin, fraction) + Vec3::Y * height;
        transform.rotation = cart_rot;
        visibility.set_if_neq(Visibility::Inherited);

        if let MovingKind::Cart(cart) = &mut load.kind {
            let units = usize::from(cargo_units);
            for (index, &entity) in cart.crates.iter().enumerate() {
                if let Ok(mut visible) = cargo.get_mut(entity) {
                    visible.set_if_neq(if index < units.div_ceil(4) {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    });
                }
            }
            for (index, entity) in cart.fruit.iter().copied().enumerate() {
                if let Some(entity) = entity
                    && let Ok(mut visible) = cargo.get_mut(entity)
                {
                    visible.set_if_neq(if index < units {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    });
                }
            }
            if let Some(rig) = &mut cart.rig
                && let Some(porter) = world.market_porter(site)
            {
                let cart_world_pos = ground_rel(at, render_origin)
                    .lerp(ground_rel(next, render_origin), fraction)
                    + Vec3::Y * height;
                let cart_world_tf =
                    Transform::from_translation(cart_world_pos).with_rotation(cart_rot);
                let yaw_rad = grocery_clerk::cardinal_facing_yaw_rad(heading);
                rig.animate(
                    &mut commands,
                    cart_ent,
                    registry.as_deref(),
                    porter,
                    fraction,
                    cart_world_tf,
                    yaw_rad,
                    dt,
                    elapsed_s,
                    &mut motion_parts,
                    &mut sim_actors,
                );
            }
        }
    }
}

impl CartRig {
    #[allow(clippy::too_many_arguments)]
    fn animate(
        &mut self,
        commands: &mut Commands,
        cart_ent: Entity,
        registry: Option<&CharacterAssetRegistry>,
        porter: sandbox_world::stock::MarketPorterPose,
        portion: f32,
        cart_world_tf: Transform,
        yaw_rad: f32,
        dt: f32,
        elapsed_s: f32,
        transforms: &mut Query<&mut Transform, (Without<MovingLoad>, Without<SimCastActor>)>,
        sim_actors: &mut Query<
            (&mut SimCastActor, &mut Transform, &mut Visibility),
            Without<MovingLoad>,
        >,
    ) {
        let moving = porter.cart.at != porter.cart.next;
        let motion = market_porter::PorterMotion {
            pitch: if moving {
                market_porter::TRAVEL_PITCH * (portion * std::f32::consts::PI).sin()
            } else {
                0.0
            },
            walk_metres: porter.walked_metres as f32 + if moving { portion } else { 0.0 },
            moving,
        };
        if let Ok(mut deck) = transforms.get_mut(self.deck) {
            *deck = motion.deck();
        }
        let worker_world_pos = cart_world_tf.transform_point(motion.worker_local_offset());
        if self.worker.actor.is_none()
            && let Some(reg) = registry
        {
            let porter_actor =
                self.worker
                    .ensure_spawned(commands, reg, worker_world_pos, yaw_rad, motion, true);
            // Guarantee zero leaked world-space CC0 actors when the chunk despawns `cart_ent`.
            commands.entity(cart_ent).observe(
                move |_removed: On<Remove<MovingLoad>>, mut commands: Commands| {
                    commands.entity(porter_actor).try_despawn();
                },
            );
            return;
        }
        if let Some(actor_ent) = self.worker.actor
            && let Ok((mut actor, mut tf, mut vis)) = sim_actors.get_mut(actor_ent)
        {
            vis.set_if_neq(Visibility::Inherited);
            market_porter::Porter::update_actor(
                &mut actor,
                &mut tf,
                worker_world_pos,
                yaw_rad,
                motion,
                dt,
                elapsed_s,
            );
        }
    }
}
