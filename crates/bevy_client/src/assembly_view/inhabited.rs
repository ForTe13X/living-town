//! Current-room goods and residents are projections of the sandbox inventories and schedules.
use super::*;
use crate::{ActiveStoreyView, Expedition, StoreySceneKey};
use sandbox_world::stock::StockContainer;
use std::collections::BTreeMap;
use worldgen::furnishing::dressing::{DressingKind, RoomDressing};

/// Identity of a visible patient rig, used by the native observation camera.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PatientFigure(pub(crate) u64);

#[path = "inhabited/bedside.rs"]
mod bedside;
#[path = "inhabited/figure.rs"]
mod figure;
pub use figure::{CharacterAssetPool, MAX_CHARACTER_ARCHETYPES};
pub(crate) use figure::{CharacterPaletteMaterial, install_palette_material, outfit_palette, skin};
#[path = "inhabited/machine_motion.rs"]
mod machine_motion;
#[path = "inhabited/metalworking.rs"]
mod metalworking;
mod occupants;
#[path = "inhabited/stock.rs"]
pub(super) mod stock;
#[path = "inhabited/woodworks.rs"]
mod woodworks;

pub(super) struct LiveAssets {
    pub(super) upper_drapes: std::sync::OnceLock<[[Handle<Mesh>; 2]; 8]>,
    pottery: std::sync::OnceLock<pottery::Catalog>,
    pub(super) pottery_fittings: std::sync::OnceLock<pottery::Models>,
    pub(super) retail_signs: retail_front::Signs,
    woodworks: woodworks::Woodworks,
    metalworking: metalworking::Models,
    pub(super) surfaces: surfaces::Materials,
    pub(super) substrate: Option<Handle<substrate::NaturalSoil>>,
    pub(super) mill_steel: Handle<StandardMaterial>,
    steam: Handle<StandardMaterial>,
    steam_sprite: Handle<Mesh>,
    orchard_print: Handle<StandardMaterial>,
    pub(super) linen: Handle<StandardMaterial>,
    resident_fabrics: Option<figure::Fabrics>,
}

/// Run after setup installs the kit, before the first chunk is meshed.
pub(crate) fn enable(
    mut assets: ResMut<ViewAssets>,
    server: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut water_materials: ResMut<Assets<surfaces::WaterMaterial>>,
    mut glass_materials: ResMut<Assets<surfaces::FacadeGlassMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    expedition: Res<Expedition>,
) {
    use bevy::image::{
        ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor,
    };
    let linen = server
        .load_builder()
        .with_settings(|settings: &mut ImageLoaderSettings| {
            settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                anisotropy_clamp: 4,
                ..ImageSamplerDescriptor::linear()
            })
        })
        .load("kits/models/field-linen.png");
    assets.live = Some(LiveAssets {
        upper_drapes: Default::default(),
        pottery: Default::default(),
        pottery_fittings: Default::default(),
        retail_signs: retail_front::Signs::load(&server),
        woodworks: woodworks::Woodworks::load(&server),
        metalworking: metalworking::Models::load(&server),
        mill_steel: materials.add(StandardMaterial {
            metallic: 0.32,
            perceptual_roughness: 0.71,
            reflectance: 0.32,
            double_sided: true,
            cull_mode: None,
            ..default()
        }),
        steam: materials.add(StandardMaterial {
            base_color_texture: Some(server.load("kits/surfaces/kettle-vapour-Diffuse.ktx2")),
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            unlit: true,
            ..default()
        }),
        steam_sprite: meshes.add(Rectangle::new(1., 1.)),
        surfaces: surfaces::Materials::new(
            &server,
            &mut materials,
            &mut water_materials,
            &mut glass_materials,
            &assets.kit,
        ),
        substrate: None,
        resident_fabrics: (expedition.world.generation_version()
            >= worldgen::regional::TAILORED_RESIDENT_REGION_GENERATOR_VERSION)
            .then(|| figure::Fabrics::procedural(&mut materials)),
        linen: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(1.55, 1.75, 2.05),
            base_color_texture: Some(linen),
            perceptual_roughness: 0.98,
            reflectance: 0.22,
            ..default()
        }),
        orchard_print: materials.add(StandardMaterial {
            base_color_texture: Some(server.load("kits/models/orchard-crate-label.png")),
            // A warm paper tint keeps the ink legible on both sides of the crate.
            base_color: Color::srgb(0.86, 0.84, 0.79),
            unlit: true,
            ..default()
        }),
    });
}

// Map the warp and weft over the dominant face in local metric coordinates.
// This keeps the weave scale consistent between folded goods and moving limbs.
pub(super) fn linen_mesh(batch: Batch) -> Mesh {
    let uv: Vec<[f32; 2]> = batch
        .positions
        .iter()
        .zip(&batch.normals)
        .map(|(&[x, y, z], &[nx, ny, nz])| {
            let (u, v) = if ny.abs() > nx.abs().max(nz.abs()) {
                (x, z)
            } else if nx.abs() > nz.abs() {
                (z, y)
            } else {
                (x, y)
            };
            [0.3 + u * 0.29, 0.3 + v * 0.29]
        })
        .collect();
    let mut mesh = batch.into_mesh();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Section {
    fittings_revision: u64,
    seed: u64,
    version: u32,
    building: Point,
    pub(super) origin: Point,
    level: i8,
    pad_y_cm: i32,
    dwelling: Option<StoreyPosition>,
    glimpse: Option<[Option<Point>; 5]>,
    lower_hall: bool,
    motel: Option<Point>,
    hotel: Option<(HotelLayout, HotelCutaway)>,
}

/// The same footprint separates interior rigs from street LODs. A storey
/// number or a nearby address alone does not put someone in a room.
pub(super) fn on_active_floor(world: &Sandbox, at: StoreyPosition) -> bool {
    world
        .active_interior()
        .and_then(|s| s.floor(at.level))
        .and_then(|f| f.cell(at.point))
        .is_some_and(|c| c.walkable())
}

impl Section {
    pub(super) fn active(
        world: &Sandbox,
        origin: Point,
        storey: Option<StoreySceneKey>,
        previous: Option<Self>,
    ) -> Option<Self> {
        let building = world.active_building_plan()?;
        if crate::on_open_shop_stair(world) {
            return None;
        }
        let level = world.player_level();
        let dwelling = world
            .occupied_dwelling()
            .or_else(|| world.occupied_patient_room())
            .map(|unit| unit.entrance);
        let glimpse = (storey.is_some_and(|key| key.open_door_from_hall.is_some())
            && building.dwellings.len() == 3
            && dwelling.is_none())
        .then(|| {
            gallery_house::doorway_glimpse(
                building,
                world.active_interior()?.floor(level)?,
                world.active_shop_access()?,
                world.player(),
                world.open_storey_doors(),
            )
        })
        .flatten()
        .map(|(_, cells)| cells);
        let lower_hall = level > 0
            && building.kind == BuildingKind::Workshop
            && previous
                .filter(|section| {
                    section.building == building.id
                        && section.level == level
                        && section.version == world.generation_version()
                        && section.seed == world.seed()
                })
                .map_or_else(
                    || {
                        storeys::shows_lower_hall(
                            level,
                            world
                                .industrial_site_at(building.id)
                                .filter(|site| site.id == building.id),
                        )
                    },
                    |section| section.lower_hall,
                );
        Some(Self {
            fittings_revision: super::fittings::models::revision(),
            seed: world.seed(),
            version: world.generation_version(),
            building: building.id,
            origin,
            level,
            pad_y_cm: (super::cellar::parcel_pad_y(world, building.id) * 100.0).round() as i32,
            dwelling,
            glimpse,
            lower_hall,
            motel: if building.kind == BuildingKind::Motel {
                motel::section_at(world, world.player())
            } else {
                None
            },
            hotel: storey.and_then(|key| key.hotel),
        })
    }

    fn stock(&self, world: &Sandbox) -> Vec<StockContainer> {
        let mut stock = world.active_stock();
        if self.lower_hall {
            stock.extend(world.stock_on_floor(0));
        }
        stock
    }

    pub(super) fn observes(&self, world: &Sandbox, at: StoreyPosition) -> bool {
        if self.level != at.level && !(self.lower_hall && at.level == 0) {
            return false;
        }
        if let Some((hotel, cutaway)) = self.hotel
            && !cutaway.observed(hotel, self.seed, at)
        {
            return false;
        }
        if let Some(owner) = self.motel
            && motel::section_at(world, at.point) != Some(owner)
        {
            return false;
        }
        let Some(building) = world.active_building_plan() else {
            return false;
        };
        let owner = building
            .dwellings
            .iter()
            .chain(world.active_patient_rooms())
            .find(|unit| {
                unit.entrance.level == at.level
                    && (unit.entrance.point == at.point
                        || unit.cells.binary_search(&at.point).is_ok())
            });
        owner.is_none_or(|unit| {
            Some(unit.entrance) == self.dwelling
                || self
                    .glimpse
                    .is_some_and(|cells| cells.contains(&Some(at.point)))
        })
    }

    /// Moveable equipment, its contacts and people all stand on the
    /// finish. Structural walls and built-in stock retain the slab origin.
    pub(super) fn finished(&self, at: StoreyPosition, kind: BuildingKind) -> Vec3 {
        self.base(at, kind) + Vec3::Y * super::room_floors::FINISH_HEIGHT
    }

    pub(super) fn base(&self, at: StoreyPosition, kind: BuildingKind) -> Vec3 {
        Vec3::new(
            (at.point.x - self.origin.x) as f32,
            FLOOR + storey_elevation(kind, at.level) + self.pad_y_cm as f32 * 0.01,
            (at.point.y - self.origin.y) as f32,
        )
    }
}

/// The section mask used to draw goods, evaluated once per observed snapshot.
pub(crate) fn exposed_fixtures(
    world: &Sandbox,
    storey: Option<StoreySceneKey>,
) -> Vec<StoreyPosition> {
    let Some(section) = Section::active(world, world.player(), storey, None) else {
        return vec![];
    };
    section
        .stock(world)
        .iter()
        .filter(|bin| section.observes(world, bin.at))
        .map(|bin| bin.at)
        .collect()
}

const MAX_POOLED_PERSONS: usize = 128;

/// A contact is valid only for the displayed stock and restore epoch. A stale or
/// absent mesh can never authorize a sale or pull the hand towards a different bin.
#[derive(Component)]
pub(crate) struct DisplayedLoaf {
    before: StockContainer,
    epoch: u64,
    relative: Transform,
}

impl DisplayedLoaf {
    pub(crate) fn pose(&self, expedition: &Expedition, bin: &StockContainer) -> Option<Transform> {
        let translation = stock::current_grip(
            &self.before,
            self.epoch,
            self.relative.translation,
            bin,
            expedition.view_restore_epoch,
            StoreyPosition {
                point: expedition.world.player(),
                level: expedition.world.player_level(),
            },
        )?;
        Some(Transform {
            translation,
            ..self.relative
        })
    }
}

#[derive(Default)]
pub(crate) struct Scene {
    section: Option<Section>,
    stock_revision: Option<u64>,
    display_epoch: u64,
    reach_pending: bool,
    viewer_chunk: Option<Entity>,
    tick: Option<u64>,
    clinical_contacts: crate::footfall_audio::ClinicalContacts,
    goods: BTreeMap<StoreyPosition, (StockContainer, Entity)>,
    dressings: BTreeMap<StoreyPosition, Vec<RoomDressing>>,
    grocery: Option<worldgen::regional::CompoundGrocery>,
    grocery_handler: Option<compound_grocery::HandlingRig>,
    lounge_trays: BTreeMap<StoreyPosition, stock::FittedTop>,
    people: BTreeMap<u64, figure::Person>,
    person_pool: Vec<figure::Person>,
    resident_positions: BTreeMap<u64, Point>,
    site_people: std::collections::BTreeSet<u64>,
    bed_surfaces: BTreeMap<StoreyPosition, f32>,
    viewer: Option<sandbox_world::agents::AgentId>,
    was_cc0_cast: bool,
    resident_binds: Option<Handle<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>,
    machinery: Vec<machine_motion::Motion>,
}

fn push_person_pool(
    pool: &mut Vec<figure::Person>,
    mut person: figure::Person,
    commands: &mut Commands,
    visibilities: &mut Query<&mut Visibility>,
) {
    if person.is_skinned() && pool.len() < MAX_POOLED_PERSONS {
        person.recycle_to_pool(commands, visibilities);
        pool.push(person);
    } else {
        commands.entity(person.root).try_despawn();
    }
}

pub(crate) fn sync(
    mut commands: Commands,
    (expedition, storeys): (Res<Expedition>, Res<ActiveStoreyView>),
    time: Res<Time>,
    (assets, server): (Res<ViewAssets>, Res<AssetServer>),
    (mut meshes, mut inverse_binds, standard_materials, mut palette_materials): (
        ResMut<Assets<Mesh>>,
        ResMut<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>,
        Res<Assets<StandardMaterial>>,
        ResMut<Assets<CharacterPaletteMaterial>>,
    ),
    mut char_pool: ResMut<CharacterAssetPool>,
    (mut transforms, mut visibilities): (Query<&mut Transform>, Query<&mut Visibility>),
    (mut scene, mut contacts): (
        Local<Scene>,
        MessageWriter<crate::footfall_audio::ResidentFootfall>,
    ),
    mut living_cast: Option<ResMut<crate::character_cast::LivingResidentCastBridge>>,
    bread: Option<Res<crate::shop_bread::LoafAssets>>,
) {
    let Some(live) = &assets.live else { return };
    let pottery_catalog = (expedition.world.generation_version()
        >= worldgen::regional::POTTERY_BLOCK_REGION_GENERATOR_VERSION)
        .then(|| live.pottery.get_or_init(|| pottery::Catalog::load(&server)));
    let section = Section::active(
        &expedition.world,
        expedition.render_origin,
        storeys.scene.map(|(key, _)| key),
        scene.section,
    );
    if section != scene.section {
        scene.dressings.clear();
        scene.lounge_trays.clear();
        let world = &expedition.world;
        scene.grocery = section
            .and_then(|_| super::compound_grocery::fit(world, world.active_building_plan()?));
        if let (Some(view), Some(plan)) = (section, world.active_building_plan())
            && let Some(mut fit) = super::dressing::Binding::new(&assets, world, plan)
        {
            for level in std::iter::once(view.level).chain(view.lower_hall.then_some(0)) {
                fit.level = level;
                scene.lounge_trays.extend(
                    fit.stock_trays()
                        .into_iter()
                        .map(|(point, tray)| (StoreyPosition { point, level }, tray)),
                );
                for &piece in fit.marks().iter() {
                    let at = StoreyPosition {
                        point: piece.anchor,
                        level,
                    };
                    scene.dressings.entry(at).or_default().push(piece);
                }
            }
        }
        if section.is_some_and(|view| view.level == 0 || view.lower_hall)
            && let Some(plan) = world.active_building_plan()
            && let Some(grade) = plan
                .resolved_storeys
                .as_ref()
                .and_then(|stack| stack.floor(0))
        {
            if let Some(facility) = world
                .civic_site_at(plan.id)
                .and_then(|site| site.recreation())
            {
                scene.lounge_trays.insert(
                    StoreyPosition {
                        point: facility.ball_cart,
                        level: 0,
                    },
                    stock::FittedTop::RecreationCart,
                );
            }
            scene.lounge_trays.extend(
                super::industrial_racks::fit(world, plan, grade)
                    .into_values()
                    .map(|rack| {
                        (
                            StoreyPosition {
                                point: rack.slot.point,
                                level: 0,
                            },
                            stock::FittedTop::IndustrialRack(rack.kind),
                        )
                    }),
            );
            if let Some(fit) = super::retail_reserve::fit(world, plan) {
                let kind = fit.kind;
                scene.lounge_trays.extend(fit.racks.into_iter().map(|rack| {
                    (
                        StoreyPosition {
                            point: rack.slot.point,
                            level: 0,
                        },
                        stock::FittedTop::RetailReserve(kind),
                    )
                }));
            }
            if let Some(fit) = super::retail_sales::fit(world, plan, grade, &assets.kit) {
                scene.lounge_trays.extend(fit.slots.into_iter().map(|slot| {
                    (
                        StoreyPosition {
                            point: slot.point,
                            level: 0,
                        },
                        stock::FittedTop::RetailSalesShelf,
                    )
                }));
            }
        }
        for (_, (_, entity)) in std::mem::take(&mut scene.goods) {
            commands.entity(entity).try_despawn();
        }
        let drained_people = std::mem::take(&mut scene.people);
        for (_, person) in drained_people {
            push_person_pool(
                &mut scene.person_pool,
                person,
                &mut commands,
                &mut visibilities,
            );
        }
        scene.resident_positions.clear();
        scene.site_people.clear();
        scene.bed_surfaces.clear();
        for machine in scene.machinery.drain(..) {
            commands.entity(machine.root).try_despawn();
        }
        if let Some(section) = section
            && (section.level == 0 || section.lower_hall)
            && let Some(site) = expedition.world.industrial_site_at(section.building)
            && site.id == section.building
        {
            for machine in site.machines() {
                let position = section.base(
                    StoreyPosition {
                        point: machine.anchor,
                        level: 0,
                    },
                    BuildingKind::Workshop,
                );
                scene.machinery.push(machine_motion::Motion::spawn(
                    machine,
                    position,
                    &mut commands,
                    &mut meshes,
                    &assets,
                ));
            }
        }
        scene.section = section;
        scene.stock_revision = None;
        scene.tick = None;
    }
    let world = &expedition.world;
    let grocery_view = section
        .filter(|view| view.level == 0 && scene.grocery.is_some())
        .map(|view| (view.building, view.origin));
    compound_grocery::sync_handler(
        &mut scene.grocery_handler,
        &mut commands,
        &mut meshes,
        &assets,
        &server,
        &mut char_pool,
        &mut transforms,
        &mut visibilities,
        world,
        grocery_view,
    );
    if let Some(ref mut bridge) = living_cast {
        bridge.contacts.clear();
    }
    let Some(section) = section else {
        scene.resident_positions.clear();
        if let Some(ref mut bridge) = living_cast {
            occupants::town(&expedition, bridge);
        }
        return;
    };
    let Some(kind) = world.active_building_kind() else {
        scene.resident_positions.clear();
        if let Some(ref mut bridge) = living_cast {
            bridge.active = false;
            bridge.residents.clear();
        }
        return;
    };
    let revision = world.stock_revision();
    // Restoring a save rebuilds the chunk entities even when the new world has
    // the same seed, fixture revision, player square and resident clock.
    let viewer_chunk = expedition
        .views
        .get(&world.player().chunk())
        .map(|chunk| chunk.entity);
    let same_viewer_chunk =
        scene.viewer_chunk == viewer_chunk && scene.display_epoch == expedition.view_restore_epoch;
    scene.display_epoch = expedition.view_restore_epoch;
    let before_contact = expedition
        .shelf_reach
        .as_ref()
        .and_then(|r| r.before_contact(world));
    let reach_changed = scene.reach_pending != before_contact.is_some();
    scene.reach_pending = before_contact.is_some();
    let refresh_goods =
        scene.stock_revision != Some(revision) || !same_viewer_chunk || reach_changed;
    scene.viewer_chunk = viewer_chunk;
    let visibility = |at: Point| {
        if section.level != 0
            || section.hotel.is_some()
            || expedition
                .views
                .get(&at.chunk())
                .is_some_and(|v| v.lod != Lod::Far)
        {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    if refresh_goods {
        let workshop = world
            .active_building_plan()
            .is_some_and(|building| workshop_equipment::enabled(world, building));
        let fitted = (section.level == 0)
            .then(|| world.active_shop_access())
            .flatten();
        let crates = fitted
            .and_then(|access| {
                shop_service::ShopDisplay::at(
                    section.version,
                    access,
                    world.active_interior()?.floor(0)?,
                )
            })
            .map(|display| StoreyPosition {
                point: display.goods,
                level: 0,
            });
        let mut stock = section.stock(world);
        if let Some(old) = before_contact
            && let Some(current) = stock.iter_mut().find(|s| s.at == old.at)
        {
            current.clone_from(old);
        }
        let preserves = super::preserves_market::site(world, section.building);
        let is_preserves =
            |at| preserves.is_some_and(|fit| super::preserves_market::sale_stock(fit, at));
        let main_display = (world.retail_specialty() == Some(ShopGoods::Groceries))
            .then(|| {
                crates.or_else(|| {
                    stock
                        .iter()
                        .filter(|bin| bin.room == RoomKind::Retail && !is_preserves(bin.at))
                        .min_by_key(|bin| {
                            let p = bin.at.point;
                            (
                                bin.role != PropRole::Shelf,
                                p.x.abs_diff(section.building.x) + p.y.abs_diff(section.building.y),
                                p,
                            )
                        })
                        .map(|bin| bin.at)
                })
            })
            .flatten();
        let tenant = work_block::address(world, section.building).map(|a| a.tenant);
        let folded_linen = (kind == BuildingKind::Hotel)
            .then(|| super::laundry::fit(world, section.building, section.level))
            .flatten()
            .and_then(|plan| plan.fixture(worldgen::hall_hotel::LaundryFixtureKind::FoldTable))
            .map(|fixture| fixture.at);
        let print_output = super::library_print::room(world, section.building)
            .and_then(|plan| plan.fixture(worldgen::regional::PrintFixtureKind::Output))
            .map(|fixture| StoreyPosition {
                point: fixture.at,
                level: 0,
            });
        let mut previous = std::mem::take(&mut scene.goods);
        for container in stock.into_iter().filter(|bin| {
            !bin.wall_mounted
                && Some(bin.at) != folded_linen
                && Some(bin.at) != print_output
                && section.observes(world, bin.at)
        }) {
            let at = container.at;
            if let Some((old, entity)) = previous.remove(&at) {
                if same_viewer_chunk && old == container {
                    scene.goods.insert(at, (container, entity));
                    continue;
                }
                commands.entity(entity).try_despawn();
            }

            if is_preserves(at) {
                let rotation = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(container.facing));
                let transform =
                    Transform::from_translation(section.base(at, kind)).with_rotation(rotation);
                let parent = commands.spawn((transform, visibility(at.point))).id();
                super::preserves_market::place_jars(
                    &mut commands,
                    &assets.preserves,
                    &container,
                    parent,
                );
                scene.goods.insert(at, (container, parent));
                continue;
            }

            if let Some(stock::FittedTop::Pottery(surface)) = scene.lounge_trays.get(&at)
                && let Some(catalog) = pottery_catalog
            {
                let transform = Transform::from_translation(section.base(at, kind)).with_rotation(
                    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(container.facing)),
                );
                let parent = commands.spawn((transform, visibility(at.point))).id();
                pottery::goods(
                    &mut commands,
                    catalog,
                    &container,
                    *surface,
                    parent,
                    &assets,
                    &mut meshes,
                );
                scene.goods.insert(at, (container, parent));
                continue;
            }
            let station = tenant.and_then(|t| t.office_station(container.room, container.role));
            let dressing = scene.dressings.get(&at);
            let dressed_tray = dressing.and_then(|pieces| {
                pieces.iter().find_map(|piece| {
                    super::dressing::stock_tray(
                        super::dressing::house_collection(world.generation_version(), kind),
                        piece,
                        &assets.kit,
                        container.room,
                        container.role,
                        station,
                    )
                })
            });
            let bookcase = dressing
                .and_then(|pieces| pieces.iter().find(|p| p.kind == DressingKind::Bookcase));
            let middle_shelf = bookcase.map(|_| {
                let mut other = container.clone();
                other
                    .stacks
                    .retain(|s| s.item != sandbox_world::stock::ItemKind::ReferenceBook);
                other
            });
            let mut rolls = Vec::new();
            let ((mut mesh, fabric, rail), loaf) = stock::display_with_contact(
                middle_shelf.as_ref().unwrap_or(&container),
                &assets.kit,
                section.hotel.and_then(|(layout, _)| {
                    (container.room == RoomKind::Kitchen
                        && layout.kitchen_station(at.point)
                            == Some(worldgen::hotel::HotelKitchenStation::Fridge))
                    .then_some(2.12)
                }),
                crates == Some(at),
                main_display.is_some(),
                stock::ReserveRack::at(world.worldgen(), at, container.role),
                scene
                    .grocery
                    .as_ref()
                    .and_then(|fit| super::compound_grocery::stock_top(fit, &container))
                    .or_else(|| super::tract_trade::stock_top(world, section.building, &container))
                    .or_else(|| {
                        workshop
                            .then(|| workshop_equipment::stock_top(container.room, container.role))
                            .flatten()
                    })
                    .or_else(|| {
                        super::neighborhood_hall::stock_top(world, section.building, &container)
                    })
                    .or_else(|| {
                        let training = super::vocational::at(world, section.building)?;
                        (at.level == 0)
                            .then(|| super::vocational::stock_top(training, at.point))
                            .flatten()
                    })
                    .or_else(|| scene.lounge_trays.get(&at).copied())
                    .or(dressed_tray.map(stock::FittedTop::Tray))
                    .or_else(|| {
                        super::dressing::plant_stock_tray(
                            world,
                            container.room,
                            container.role,
                            &assets.kit,
                        )
                        .map(stock::FittedTop::Tray)
                    })
                    .or_else(|| {
                        tenant
                            .and_then(|t| {
                                if let Some(station) = station {
                                    return work_block::office::tray(station);
                                }
                                (container.role == PropRole::Table
                                    && work_block::samples::eligible(
                                        t,
                                        at.point,
                                        container.role,
                                        Some(FloorCellKind::Room(container.room)),
                                    ))
                                .then_some((work_block::samples::STAND, work_block::samples::TRAY))
                            })
                            .map(stock::FittedTop::Tray)
                    }),
                bread.as_ref().map(|_| &mut rolls),
            );
            if let Some(case) = bookcase {
                let books = container
                    .stacks
                    .iter()
                    .find(|s| s.item == sandbox_world::stock::ItemKind::ReferenceBook)
                    .map_or(0, |s| s.quantity);
                super::dressing::book_stock(&mut mesh, case.variant, books);
            }
            let faces = (main_display == Some(at)).then(|| stock::showcard(&mut mesh, rail));
            let transform = Transform::from_translation(section.base(at, kind)).with_rotation(
                Quat::from_rotation_y(-FRAC_PI_2 * f32::from(container.facing)),
            );
            let mut display = commands.spawn((transform, visibility(at.point)));
            if let Some(contact) = loaf {
                display.insert(DisplayedLoaf {
                    before: container.clone(),
                    epoch: expedition.view_restore_epoch,
                    relative: Transform::from_rotation(transform.rotation).mul_transform(contact),
                });
            }
            if container.role == PropRole::Chair {
                display.insert(crate::character_cast::PullableChairAnchor {
                    base_translation: transform.translation,
                });
            }
            if !mesh.positions.is_empty() {
                display.insert((
                    Mesh3d(meshes.add(mesh.into_mesh())),
                    MeshMaterial3d(assets.material.clone()),
                ));
            }
            let id = display.id();
            if let Some(fit) = &scene.grocery
                && bread.is_some()
            {
                super::compound_grocery::tickets(&mut commands, id, fit, &container, &rolls);
            }
            if let Some(assets) = bread.as_deref() {
                for pose in rolls {
                    commands.spawn((
                        Name::new("Retail roll"),
                        Mesh3d(assets.0.clone()),
                        MeshMaterial3d(assets.1.clone()),
                        pose,
                        ChildOf(id),
                    ));
                }
            }
            if !fabric.positions.is_empty() {
                commands.spawn((
                    Mesh3d(meshes.add(linen_mesh(fabric))),
                    MeshMaterial3d(live.linen.clone()),
                    ChildOf(id),
                ));
            }
            if let Some(faces) = faces {
                let rectangle = meshes.add(Rectangle::new(0.48, 0.32));
                for face in faces {
                    commands.spawn((
                        Mesh3d(rectangle.clone()),
                        MeshMaterial3d(live.orchard_print.clone()),
                        NotShadowCaster,
                        face,
                        ChildOf(id),
                    ));
                }
            }
            scene.goods.insert(at, (container, id));
        }
        for (_, (_, id)) in previous {
            commands.entity(id).try_despawn();
        }
        scene.stock_revision = Some(revision);
    }
    let tick = world.inhabitant_tick();
    // Route ALL indoor residents (ISO, ArchViz, `proc_interior`, hospital patients, and bed-rest
    // sleepers) through canonical CC0 v3 whenever `LivingResidentCastBridge` is installed.
    let use_cc0_cast = living_cast.is_some();
    let viewer = world.active_protagonist_id();
    if scene.tick != Some(tick)
        || refresh_goods
        || scene.was_cc0_cast != use_cc0_cast
        || scene.viewer != Some(viewer)
    {
        scene.viewer = Some(viewer);
        let mut previous = std::mem::take(&mut scene.people);
        let previous_positions = std::mem::take(&mut scene.resident_positions);
        if use_cc0_cast {
            for (_, person) in std::mem::take(&mut previous) {
                commands.entity(person.root).try_despawn();
            }
            for person in scene.person_pool.drain(..) {
                commands.entity(person.root).try_despawn();
            }
        }
        let mut residents = world.inhabitants();
        let resident_binds = (!use_cc0_cast
            && world.generation_version()
                >= worldgen::regional::SKINNED_RESIDENT_REGION_GENERATOR_VERSION)
            .then(|| {
                scene
                    .resident_binds
                    .get_or_insert_with(|| inverse_binds.add(figure::inverse_binds()))
                    .clone()
            });
        if section.lower_hall {
            residents.extend(world.mill_floor_workers());
        }
        for machine in &mut scene.machinery {
            machine.observe(&residents);
        }
        let next_tick =
            same_viewer_chunk && scene.tick.and_then(|t| t.checked_add(1)) == Some(tick);
        for cue in scene
            .clinical_contacts
            .observe(world, &residents, next_tick)
        {
            contacts.write(crate::footfall_audio::ResidentFootfall(cue));
        }
        let player_point = world.player();
        let active_protagonist_id = world.active_protagonist_id();
        let active_protagonist_stable = world
            .agent_store()
            .get_warm(active_protagonist_id)
            .map(|w| w.stable_id)
            .filter(|&sid| sid != 0);
        scene.site_people.clear();
        scene.site_people.extend(residents.iter().map(|r| r.id));
        let mut observed: Vec<_> = residents
            .into_iter()
            .filter(|npc| {
                section.observes(world, npc.at)
                    && active_protagonist_stable != Some(npc.id)
                    && world.agent_store().slot_for_stable_id(npc.id) != Some(active_protagonist_id)
            })
            .collect();
        observed.sort_by_key(|npc| {
            let dx = i64::from(npc.at.point.x) - i64::from(player_point.x);
            let dy = i64::from(npc.at.point.y) - i64::from(player_point.y);
            (dx * dx + dy * dy, npc.id)
        });
        let mut bridged_residents = Vec::new();
        // Collect `FurnAffordanceSDF`s for the active building floor (plus domestic/activity/transit
        // categories) so `zeroclip_v14` & WGPU OGC cloth/hair collide cleanly against every seat,
        // table, bench, desk, counter, bed, and transit shelter!
        let floor_furn_sdfs = collect_floor_furn_sdfs(world, section, kind);
        scene.bed_surfaces.clear();
        for (point, sdf) in &floor_furn_sdfs {
            if sdf.kind == worldgen::furnishing::affordance::FurnKind::Bed {
                let at = StoreyPosition {
                    point: *point,
                    level: section.level,
                };
                scene
                    .bed_surfaces
                    .insert(at, section.base(at, kind).y + sdf.seat_surface_y);
            }
        }
        for resident in observed
            .into_iter()
            .take(super::crowd::MAX_LOD0_HERO_ENTITIES)
        {
            if next_tick
                && let Some(&old_at) = previous_positions.get(&resident.id)
                && let Some(cue) =
                    crate::footfall_audio::household_step(world, &resident, old_at, || {
                        world
                            .active_building_plan()
                            .and_then(|p| super::dressing::Binding::new(&assets, world, p))
                            .is_some_and(|mut fit| {
                                fit.level = resident.at.level;
                                fit.rug_at(resident.at.point)
                            })
                    })
            {
                contacts.write(crate::footfall_audio::ResidentFootfall(cue));
            }
            scene
                .resident_positions
                .insert(resident.id, resident.at.point);
            let mut pos = section.base(resident.seated_at.unwrap_or(resident.at), kind);
            if resident.seated_at.is_some()
                && world
                    .cinema_auditoriums()
                    .is_some_and(|halls| halls.len() > 1)
            {
                pos += crate::assembly_view::public_venue::occupant_offset(
                    resident.facing,
                    resident.id,
                );
            }
            let patient = world.generation_version()
                >= worldgen::regional::OPEN_WARD_REGION_GENERATOR_VERSION
                && kind == BuildingKind::Hospital
                && resident.patient_bed.is_some();
            let mattress = bedside::Mattress::occupied(world, &section, &resident, kind);
            if use_cc0_cast {
                bridged_residents.push(build_observed_living_resident(
                    world,
                    kind,
                    &resident,
                    pos,
                    patient,
                    mattress,
                    &floor_furn_sdfs,
                    visibility(resident.at.point) != Visibility::Hidden,
                ));
                continue;
            }
            let mut person = if let Some(existing) = previous.remove(&resident.id) {
                existing
            } else if resident_binds.is_some()
                && let Some(mut pooled) = scene.person_pool.pop()
            {
                pooled.rebind_from_pool(
                    &resident,
                    pos,
                    patient,
                    &mut commands,
                    &mut meshes,
                    &assets,
                    &mut char_pool,
                    &standard_materials,
                    &mut palette_materials,
                    &mut transforms,
                    &mut visibilities,
                );
                pooled
            } else {
                figure::Person::spawn(
                    &resident,
                    pos,
                    patient,
                    &mut commands,
                    &mut meshes,
                    &assets,
                    &mut char_pool,
                    &standard_materials,
                    &mut palette_materials,
                    resident_binds
                        .as_ref()
                        .map(|transforms| figure::SkinBinding {
                            transforms,
                            detailed_heads: world.generation_version()
                                >= worldgen::regional::GROUNDED_NATURE_REGION_GENERATOR_VERSION,
                        }),
                )
            };
            person.update(
                &resident,
                pos,
                world,
                &mut commands,
                &mut meshes,
                &assets,
                &mut char_pool,
                &standard_materials,
                &mut palette_materials,
            );
            person.rest_on(mattress);
            scene.people.insert(resident.id, person);
        }
        for (_, person) in previous {
            push_person_pool(
                &mut scene.person_pool,
                person,
                &mut commands,
                &mut visibilities,
            );
        }
        if let Some(ref mut bridge) = living_cast {
            bridge.active = true;
            bridge.residents = bridged_residents;
        }
        scene.tick = Some(tick);
        scene.was_cc0_cast = use_cc0_cast;
    }
    for machine in &mut scene.machinery {
        machine.animate(time.delta_secs(), &mut transforms, &mut visibilities);
    }
    for (at, (_, entity)) in &scene.goods {
        if let Ok(mut current) = visibilities.get_mut(*entity) {
            current.set_if_neq(visibility(at.point));
        }
    }
    if let Some(ref mut bridge) = living_cast {
        for obs in &mut bridge.residents {
            if let Some(&pt) = scene.resident_positions.get(&obs.resident_id) {
                obs.visible = visibility(pt) != Visibility::Hidden;
            }
        }
        occupants::grid(&expedition, section, kind, &scene, bridge, |p| {
            visibility(p) != Visibility::Hidden
        });
    } else {
        for person in scene.people.values_mut() {
            if let Ok(mut current) = visibilities.get_mut(person.root) {
                current.set_if_neq(visibility(person.at));
            }
            person.animate(time.delta_secs(), &mut transforms);
        }
    }
}

/// Project one observed indoor [`sandbox_world::inhabitants::Resident`] (including hospital
/// patients and bed-resting sleepers) onto the canonical CC0 v3 [`LivingResidentCastBridge`].
#[allow(clippy::too_many_arguments)]
fn build_observed_living_resident(
    world: &Sandbox,
    kind: BuildingKind,
    resident: &sandbox_world::inhabitants::Resident,
    base_pos: Vec3,
    patient: bool,
    mattress: Option<bedside::Mattress>,
    floor_furn_sdfs: &[(
        worldgen::Point,
        worldgen::furnishing::affordance::FurnAffordanceSDF,
    )],
    visible: bool,
) -> crate::character_cast::ObservedLivingResident {
    use sandbox_world::{
        inhabitants::Activity,
        resident_dna::{DNA_REFERENCE_YEAR, ResidentDNA},
        site_cast_sim::ActorPosture,
    };

    let mut pos = base_pos;
    let mut yaw_rad = std::f32::consts::PI - FRAC_PI_2 * f32::from(resident.facing);
    let dna = resident.dna.unwrap_or_else(|| {
        ResidentDNA::from_resident(
            resident.id,
            DNA_REFERENCE_YEAR.saturating_sub(u16::from(resident.age_years)),
            (resident.id % 12) as u8,
            if patient {
                "Patient"
            } else {
                resident.occupation
            },
            resident.interior_use,
            resident.temperament,
            resident.appearance,
        )
    });
    let h_scale = crate::character_cast::living_height_scale(dna.seed);

    let agent_slot = world.agent_store().slot_for_stable_id(resident.id);
    let current_atomic = agent_slot.map_or(0, |id| world.agent_store().current_atomic_of(id));
    let work_role_code = agent_slot
        .map(|id| world.agent_work_role_code(id))
        .filter(|&code| code != 0)
        .unwrap_or_else(|| {
            crate::character_cast::LaborWorkwearProfile::from_occupation_and_use(
                resident.occupation,
                resident.interior_use,
            )
            .to_work_role_code()
        });
    let warm_carrying = agent_slot.and_then(|id| {
        world
            .agent_store()
            .warm()
            .get(id.0 as usize)
            .and_then(|w| w.carrying_item())
    });
    let carrying_item = resident.carrying.or(warm_carrying);
    let sleeping = mattress.is_some()
        || resident.resting_at.is_some()
        || current_atomic == sandbox_world::agents::atomic_code::SLEEP
        || agent_slot.is_some_and(|id| {
            world
                .agent_store()
                .kinematics()
                .get(id.0 as usize)
                .is_some_and(|k| (k.flags & sandbox_world::agents::FLAG_SLEEPING) != 0)
        });

    if let Some(bed) = mattress {
        let (bed_pos, bed_yaw) = bed.supine_cc0_pose(h_scale);
        pos = bed_pos;
        yaw_rad = bed_yaw;
    } else if sleeping {
        let bed_pt = resident.resting_at.unwrap_or(resident.at).point;
        if let Some((_, bed_sdf)) = floor_furn_sdfs.iter().find(|(pt, sdf)| {
            *pt == bed_pt && sdf.kind == worldgen::furnishing::affordance::FurnKind::Bed
        }) {
            pos.y =
                bedside::cc0_supine_root_y(base_pos.y + bed_sdf.seat_surface_y + 0.105, h_scale);
        }
    } else if kind == BuildingKind::Shop && resident.at.level == 0 && resident.seated_at.is_none() {
        pos.y += super::room_floors::FINISH_HEIGHT;
    }

    let seat_affordance = (!sleeping)
        .then(|| {
            resident
                .seated_at
                .or(resident.assigned_seat)
                .or(resident.home_activity_fixture)
                .and_then(|sp| {
                    floor_furn_sdfs
                        .iter()
                        .find(|(pt, _)| *pt == sp.point)
                        .map(|(_, sdf)| sdf.clone())
                })
        })
        .flatten();
    let nearby_furn_sdfs = build_nearby_furn_sdfs(floor_furn_sdfs, resident.at.point);

    let posture = if sleeping {
        ActorPosture::SupineBed
    } else if current_atomic != sandbox_world::agents::atomic_code::NONE {
        use sandbox_world::agents::atomic_code as ac;
        match current_atomic {
            ac::USE_TOILET => ActorPosture::UseToilet,
            ac::TAKE_SHOWER => ActorPosture::TakeShower,
            ac::WASH_HANDS | ac::BRUSH_TEETH => ActorPosture::WashHands,
            ac::SLEEP => ActorPosture::SupineBed,
            ac::EAT_MEAL | ac::LUNCH_BREAK | ac::DINE_OUT | ac::LEISURE_RESTAURANT => {
                ActorPosture::SitTable
            }
            ac::LEISURE_READING | ac::ATTEND_SCHOOL | ac::VISIT_LIBRARY => ActorPosture::SitReading,
            ac::OPERATE_MACHINE => ActorPosture::OperateMachine,
            ac::CLEAN_RESTROOM => ActorPosture::CleanSweep,
            ac::TREAT_PATIENT => ActorPosture::TreatPatient,
            ac::COOK_STOVE | ac::PREPARE_MEAL => ActorPosture::CookStove,
            ac::REPAIR_UTILITY => ActorPosture::RepairUtility,
            ac::WORK_SHIFT
            | ac::CLOCK_IN
            | ac::CLOCK_OUT
            | ac::MAKE_COFFEE
            | ac::RESTOCK_SHELF
            | ac::DISPATCH_FREIGHT
            | ac::DO_LAUNDRY => ActorPosture::WorkTending,
            ac::SHOP_GROCERIES | ac::SHOP_TOILETRIES | ac::LEISURE_SHOPPING | ac::BUY_APPAREL => {
                if carrying_item.is_some() && resident.activity == Activity::Walking {
                    ActorPosture::CarryBag
                } else {
                    ActorPosture::ShopBrowse
                }
            }
            ac::ENTERTAINMENT
            | ac::LEISURE_PARTYING
            | ac::LEISURE_KARAOKE
            | ac::LEISURE_GAMING
            | ac::LEISURE_SPORTS
            | ac::LEISURE_GYM => ActorPosture::EntertainCheer,
            ac::SOCIALIZE | ac::CIVIC_ERRAND => ActorPosture::ConverseNatural,
            ac::SEEK_MEDICAL => ActorPosture::SitTable,
            ac::SEEK_WARMTH => ActorPosture::RestStretch,
            ac::RELIEVE_STRESS => ActorPosture::IdleRelaxed,
            ac::COMMUTE => {
                if carrying_item.is_some() {
                    ActorPosture::CarryBag
                } else {
                    ActorPosture::WalkNatural
                }
            }
            code => ActorPosture::from_atomic_code(code),
        }
    } else if kind == BuildingKind::Shop
        && resident.seated_at.is_none()
        && carrying_item.is_none()
        && matches!(
            resident.activity,
            Activity::Eating | Activity::Waiting | Activity::Working
        )
    {
        ActorPosture::IdleRelaxed
    } else {
        ActorPosture::from_resident_context(
            resident.activity,
            resident.seated_at.is_some(),
            carrying_item.is_some(),
            resident.interior_use,
            resident.id,
        )
    };
    let held_prop = if sleeping {
        sandbox_world::site_cast_sim::ActorHeldProp::None
    } else {
        crate::character_cast::held_prop_for_carried_item(carrying_item, posture)
    };
    let working = !sleeping
        && !patient
        && (resident.activity == Activity::Working
            || matches!(
                posture,
                ActorPosture::WorkTending
                    | ActorPosture::OperateMachine
                    | ActorPosture::CleanSweep
                    | ActorPosture::TreatPatient
                    | ActorPosture::CookStove
                    | ActorPosture::RepairUtility
            ));
    let wardrobe_override =
        patient.then(|| crate::character_cast::clinical_patient_wardrobe_spec(dna));

    crate::character_cast::ObservedLivingResident {
        resident_id: resident.id,
        dna,
        posture,
        held_prop,
        carrying_item,
        sleeping,
        current_atomic,
        work_role_code,
        world_pos: pos,
        yaw_rad,
        phase_offset_s: (resident.appearance & 31) as f32 * 0.11,
        visible,
        working,
        seat_affordance,
        nearby_furn_sdfs,
        is_patient: patient,
        wardrobe_override,
    }
}

/// Smooth 16-sided turned profile with interpolated radial normals.
/// Rows give height and half-width/depth around the centre.
fn profile(mesh: &mut Batch, origin: Vec3, rows: &[[f32; 3]], tint: Tint) {
    const SIDES: usize = 16;
    let first = mesh.positions.len();
    let idx = |row: usize, side: usize| first + row * SIDES + side;
    for &[y, rx, rz] in rows {
        for side in 0..SIDES {
            let angle = std::f32::consts::TAU * side as f32 / SIDES as f32;
            let (s, c) = angle.sin_cos();
            let pos = origin + Vec3::new(rx * s, y, rz * c);
            // Smooth elliptical radial normal (avoids faceted octagon seams).
            let nx = if rx.abs() > 1e-4 { s / rx } else { s };
            let nz = if rz.abs() > 1e-4 { c / rz } else { c };
            let n = Vec3::new(nx, 0.0, nz).normalize_or(Vec3::Z);
            mesh.positions.push(pos.to_array());
            mesh.normals.push(n.to_array());
            mesh.colors.push(tint);
        }
    }
    for row in 0..rows.len().saturating_sub(1) {
        let dy = rows[row + 1][0] - rows[row][0];
        let dr = ((rows[row + 1][1] - rows[row][1]) + (rows[row + 1][2] - rows[row][2])) * 0.5;
        let slope_y = if dy.abs() > 1e-4 { -dr / dy } else { 0.0 }.clamp(-0.65, 0.65);
        for side in 0..SIDES {
            let a = idx(row, side);
            let n = Vec3::from_array(mesh.normals[a]);
            mesh.normals[a] = Vec3::new(n.x, (n.y + slope_y).clamp(-0.7, 0.7), n.z)
                .normalize_or(Vec3::Y)
                .to_array();
            let next = (side + 1) % SIDES;
            let [i0, i1, i2, i3] =
                [a, idx(row, next), idx(row + 1, next), idx(row + 1, side)].map(|k| k as u32);
            mesh.indices.extend([i0, i1, i2, i0, i2, i3]);
        }
    }
    // Bottom and top caps with crisp flat cap normals.
    for (cap_row, normal) in [(0usize, Vec3::NEG_Y), (rows.len() - 1, Vec3::Y)] {
        let cap_base = mesh.positions.len() as u32;
        for side in 0..SIDES {
            let p = mesh.positions[idx(cap_row, side)];
            mesh.positions.push(p);
            mesh.normals.push(normal.to_array());
            mesh.colors.push(tint);
        }
        for side in 1..(SIDES as u32 - 1) {
            if cap_row == 0 {
                mesh.indices
                    .extend([cap_base, cap_base + side + 1, cap_base + side]);
            } else {
                mesh.indices
                    .extend([cap_base, cap_base + side, cap_base + side + 1]);
            }
        }
    }
}

fn collect_floor_furn_sdfs(
    world: &Sandbox,
    section: Section,
    kind: BuildingKind,
) -> Vec<(
    worldgen::Point,
    worldgen::furnishing::affordance::FurnAffordanceSDF,
)> {
    use std::collections::BTreeSet;
    use worldgen::furnishing::affordance::{
        FurnAffordanceSDF, FurnKind, affordance_for_activity_role, affordance_for_domestic_role,
        affordance_for_prop_slot, affordance_for_seating_form, affordance_for_transit_seat,
    };

    let mut out = Vec::new();
    let mut covered_pts = BTreeSet::new();
    let origin_pt = section.origin;

    let push_sdf = |out: &mut Vec<(worldgen::Point, FurnAffordanceSDF)>,
                    covered_pts: &mut BTreeSet<worldgen::Point>,
                    pt: worldgen::Point,
                    sdf: FurnAffordanceSDF,
                    mark_covered: bool| {
        let floor_y = section
            .base(
                StoreyPosition {
                    point: pt,
                    level: section.level,
                },
                kind,
            )
            .y;
        out.push((
            pt,
            sdf.translated([-(origin_pt.x as f32), floor_y, -(origin_pt.y as f32)]),
        ));
        if mark_covered {
            covered_pts.insert(pt);
        }
    };

    if let Some(plan) = world.active_building_plan() {
        let fallback_storeys;
        let storeys = if let Some(resolved) = plan.resolved_storeys.as_deref() {
            resolved
        } else {
            fallback_storeys = worldgen::storeys::plan_building(plan);
            &fallback_storeys
        };

        // 1. Register `seating_groups` first so wide upholstered `FurnKind::Armchair` / `FurnKind::Sofa`
        //    affordances (full ±0.44 m side armrests + backrest capsules) ALWAYS take precedence over
        //    generic `PropRole::Chair` (`0.22 m` bistro chair) on the same tile!
        let register_seating_group =
            |out: &mut Vec<(worldgen::Point, FurnAffordanceSDF)>,
             covered_pts: &mut BTreeSet<worldgen::Point>,
             group: &worldgen::furnishing::seating::SeatingGroup| {
                for &seat_pt in &group.seats {
                    let sdf = affordance_for_seating_form(group.form, seat_pt, group.facing);
                    push_sdf(out, covered_pts, seat_pt, sdf, true);
                }
                if let Some(side_pt) = group.side_table {
                    let sdf = FurnAffordanceSDF::for_kind(
                        FurnKind::CafeTable,
                        [side_pt.x as f32, 0.0, side_pt.y as f32],
                        group.facing,
                    );
                    push_sdf(out, covered_pts, side_pt, sdf, true);
                }
                if let Some(coffee) = group.coffee_table {
                    let sdf = FurnAffordanceSDF::for_kind(
                        FurnKind::CafeTable,
                        [coffee.point.x as f32, 0.0, coffee.point.y as f32],
                        coffee.facing,
                    );
                    push_sdf(out, covered_pts, coffee.point, sdf, true);
                }
            };

        if let Some(floor) = storeys.floor(section.level) {
            for group in worldgen::furnishing::seating::seating_groups(
                world.seed(),
                world.generation_version(),
                plan,
                floor,
            ) {
                register_seating_group(&mut out, &mut covered_pts, &group);
            }
        }

        // 2. Register regional bank waiting sofas & clinical waiting lounge armchairs/sofas.
        if let sandbox_world::WorldSource::Region(region) = world.worldgen()
            && let Some(branch) = region.bank_branch(plan.id)
            && branch.level == section.level
            && let Some(sofa) = branch.waiting_sofa.as_ref()
        {
            register_seating_group(&mut out, &mut covered_pts, sofa);
        }
        for alcove in super::clinical::alcoves(world, plan) {
            if alcove.level != section.level {
                continue;
            }
            if let Some(waiting) = alcove.waiting.as_ref() {
                for slot in waiting.sofa {
                    let sdf = FurnAffordanceSDF::for_kind(
                        FurnKind::Sofa,
                        [slot.point.x as f32, 0.0, slot.point.y as f32],
                        slot.facing,
                    );
                    push_sdf(&mut out, &mut covered_pts, slot.point, sdf, true);
                }
                for slot in waiting.facing_seats.into_iter().flatten() {
                    let sdf = FurnAffordanceSDF::for_kind(
                        FurnKind::Armchair,
                        [slot.point.x as f32, 0.0, slot.point.y as f32],
                        slot.facing,
                    );
                    push_sdf(&mut out, &mut covered_pts, slot.point, sdf, true);
                }
            }
        }

        // 3. Register domestic & activity group fixtures.
        for room in plan.domestic_rooms(section.level) {
            for fix in &room.fixtures {
                if let Some(sdf) = affordance_for_domestic_role(fix.role, fix.point, fix.facing) {
                    push_sdf(&mut out, &mut covered_pts, fix.point, sdf, true);
                }
            }
        }

        for group in worldgen::furnishing::activity::activity_groups(plan, section.level) {
            for fix in &group.fixtures {
                if let Some(sdf) = affordance_for_activity_role(fix.role, fix.point, fix.facing) {
                    push_sdf(&mut out, &mut covered_pts, fix.point, sdf, true);
                }
            }
        }

        // 4. Register remaining floor props, upgrading `dressing` lounge chairs (`living-armchair.glb`,
        //    `parlor-chenille-chair.glb`, hotel/motel lobby lounge chairs) to `FurnKind::Armchair`.
        let replaces_living_chairs = world.generation_version()
            >= worldgen::regional::FOCAL_FURNITURE_REGION_GENERATOR_VERSION
            && (matches!(
                plan.kind,
                BuildingKind::House
                    | BuildingKind::Apartment
                    | BuildingKind::Hotel
                    | BuildingKind::Motel
            ) || (section.level > 0
                && plan.kind == BuildingKind::Shop
                && !plan.dwellings.is_empty()));
        let props = plan
            .resolved_storeys
            .as_ref()
            .and_then(|s| s.floor(section.level))
            .map(|f| f.props.as_slice())
            .unwrap_or(plan.props.as_slice());
        for &slot in props {
            if covered_pts.contains(&slot.point) {
                continue;
            }
            let room = plan
                .room_tiles
                .iter()
                .find(|&&(p, _)| p == slot.point)
                .map_or(worldgen::RoomKind::Circulation, |&(_, r)| r);
            let sdf = if slot.role == PropRole::Chair
                && replaces_living_chairs
                && matches!(
                    room,
                    worldgen::RoomKind::Living | worldgen::RoomKind::Reception
                ) {
                Some(FurnAffordanceSDF::for_kind(
                    FurnKind::Armchair,
                    [slot.point.x as f32, 0.0, slot.point.y as f32],
                    slot.facing,
                ))
            } else {
                affordance_for_prop_slot(slot, room)
            };
            if let Some(sdf) = sdf {
                push_sdf(&mut out, &mut covered_pts, slot.point, sdf, false);
            }
        }
    }

    if section.level == 0
        && let sandbox_world::WorldSource::Region(region) = world.worldgen()
    {
        for bus_loop in region.bus_loops() {
            for stop in &bus_loop.stops {
                if let Some(shelter) = stop.shelter {
                    let facing = match shelter.forward {
                        [0, -1] => 0,
                        [1, 0] => 1,
                        [0, 1] => 2,
                        _ => 3,
                    };
                    let sdf = affordance_for_transit_seat(shelter.center, facing);
                    out.push((
                        shelter.center,
                        sdf.translated([
                            -(origin_pt.x as f32),
                            FLOOR + section.pad_y_cm as f32 * 0.01,
                            -(origin_pt.y as f32),
                        ]),
                    ));
                }
            }
        }
    }

    out
}

pub(crate) fn build_nearby_furn_sdfs(
    floor_furn_sdfs: &[(
        worldgen::Point,
        worldgen::furnishing::affordance::FurnAffordanceSDF,
    )],
    resident_pt: worldgen::Point,
) -> Vec<worldgen::furnishing::affordance::FurnAffordanceSDF> {
    floor_furn_sdfs
        .iter()
        .filter(|(pt, _)| (pt.x - resident_pt.x).abs() <= 2 && (pt.y - resident_pt.y).abs() <= 2)
        .take(4)
        .map(|(_, sdf)| sdf.clone())
        .collect()
}

fn ink(rgb: [u8; 3]) -> Tint {
    Color::srgb_u8(rgb[0], rgb[1], rgb[2])
        .to_linear()
        .to_f32_array()
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{IndustryKind, regional::RegionalWorld};

    #[test]
    fn industrial_mezzanine_displays_grade_and_upper_inventory_at_their_own_heights() {
        let region = RegionalWorld::with_version(731, 14).unwrap();
        let site = *region
            .industrial_sites()
            .iter()
            .find(|s| s.kind == IndustryKind::Fabrication)
            .unwrap();
        let plan = site.plan();
        let stairs = &plan.resolved_storeys.as_ref().unwrap().stairs[0];
        let mut world = Sandbox::from_region_at(region, stairs.lower.point).unwrap();
        let grade = Section::active(&world, plan.id, None, None).unwrap();
        let downstairs = grade.stock(&world);
        assert!(!downstairs.is_empty() && downstairs.iter().all(|bin| bin.at.level == 0));
        assert!(world.use_stairs(true));
        let mezzanine = Section::active(&world, plan.id, None, Some(grade)).unwrap();
        let upstairs = world.active_stock();
        assert!(!upstairs.is_empty());
        let stock = mezzanine.stock(&world);
        assert_eq!(stock.len(), downstairs.len() + upstairs.len());
        for bin in downstairs.iter().chain(&upstairs) {
            assert!(stock.contains(bin) && mezzanine.observes(&world, bin.at));
            assert_eq!(
                mezzanine.base(bin.at, plan.kind).y,
                FLOOR + storey_elevation(plan.kind, bin.at.level)
            );
        }
    }

    #[test]
    fn floor_furn_sdfs_register_armchair_and_sofa_for_seating_groups_and_waiting_lounges() {
        use worldgen::furnishing::affordance::FurnKind;

        let seed = 191;
        let version = worldgen::regional::BANK_BRANCH_REGION_GENERATOR_VERSION;
        let region = RegionalWorld::with_version(seed, version).unwrap();
        let (bank_level, plan_id, plan_kind, spawn_pt, seat_pt) = {
            let bank = region
                .bank_branches()
                .find(|b| {
                    b.level == 0
                        && b.waiting_sofa.is_some()
                        && region.tile(b.customer).terrain == Terrain::Floor
                })
                .expect("grade bank with waiting sofa");
            let plan = region
                .buildings_in_chunk(bank.building.chunk())
                .into_iter()
                .find(|p| p.id == bank.building)
                .expect("bank building plan");
            let sofa = bank.waiting_sofa.as_ref().unwrap();
            (bank.level, plan.id, plan.kind, bank.customer, sofa.seats[0])
        };

        let world = Sandbox::from_region_at(region, spawn_pt).unwrap();
        let mut section = Section::active(&world, plan_id, None, None).unwrap();
        section.level = bank_level;
        let sdfs = collect_floor_furn_sdfs(&world, section, plan_kind);
        let first_match = sdfs
            .iter()
            .find(|(pt, _)| *pt == seat_pt)
            .map(|(_, sdf)| sdf)
            .expect("seating_groups waiting sofa seat must have a registered SDF");
        assert!(
            matches!(first_match.kind, FurnKind::Sofa | FurnKind::Armchair),
            "expected Sofa/Armchair SDF on lounge seat, got {:?}",
            first_match.kind
        );
        assert!(
            !first_match.obstacles.is_empty()
                && first_match.obstacles.len()
                    <= worldgen::furnishing::affordance::MAX_FURN_OBSTACLES
        );
    }

    #[test]
    fn patient_and_bed_rest_residents_route_through_cc0_living_bridge() {
        use sandbox_world::{
            inhabitants::{Activity, Resident, Temperament},
            site_cast_sim::{ActorHeldProp, ActorPosture},
        };
        use worldgen::furnishing::{
            InteriorUse,
            affordance::{FurnAffordanceSDF, FurnKind},
        };

        let world = Sandbox::new(42);
        let head_pt = Point::new(10, 12);
        let head_pos = Vec3::new(10.0, FLOOR, 12.0);
        let foot_pos = Vec3::new(11.0, FLOOR, 12.0);
        let clinical_bed = bedside::Mattress::between(head_pos, foot_pos);
        let inn_bed = clinical_bed.with_inn_drop();

        let mk_resident = |id: u64,
                           occupation: &'static str,
                           interior_use: InteriorUse,
                           activity: Activity,
                           patient_bed: Option<StoreyPosition>,
                           guest_bed: Option<StoreyPosition>,
                           resting_at: Option<StoreyPosition>| Resident {
            id,
            name: String::new(),
            occupation,
            interior_use,
            temperament: Temperament::Steady,
            appearance: id.wrapping_mul(0x9E37_79B9_7F4A_7C15),
            age_years: 36,
            dna: None,
            social: None,
            at: StoreyPosition {
                point: head_pt,
                level: 0,
            },
            seated_at: None,
            home_activity: None,
            home_activity_fixture: None,
            watching: None,
            assigned_seat: None,
            assigned_projector: None,
            patient_bed,
            guest_bed,
            resting_at,
            linen_for: None,
            linen_bed: None,
            clinical_counter: None,
            clinical_source: None,
            bank_counter: None,
            warehouse_work: None,
            facing: 1,
            activity,
            hunger: 0,
            meals: 0,
            jobs: 0,
            deliveries: 0,
            carrying: None,
        };

        let bed_slot = StoreyPosition {
            point: head_pt,
            level: 0,
        };

        // 1. Hospital patient resting on a clinical ward bed -> clinical gown + SupineBed + mattress pose.
        let resting_patient = mk_resident(
            701,
            "Patient",
            InteriorUse::Clinical,
            Activity::Resting,
            Some(bed_slot),
            None,
            None,
        );
        let obs_patient_bed = build_observed_living_resident(
            &world,
            BuildingKind::Hospital,
            &resting_patient,
            head_pos,
            true,
            Some(clinical_bed),
            &[],
            true,
        );
        let h_patient = crate::character_cast::living_height_scale(obs_patient_bed.dna.seed);
        let (expected_pos, expected_yaw) = clinical_bed.supine_cc0_pose(h_patient);
        assert!(obs_patient_bed.is_patient);
        assert!(obs_patient_bed.wardrobe_override.is_some());
        assert!(obs_patient_bed.sleeping);
        assert!(!obs_patient_bed.working);
        assert_eq!(obs_patient_bed.posture, ActorPosture::SupineBed);
        assert_eq!(obs_patient_bed.held_prop, ActorHeldProp::None);
        assert!(obs_patient_bed.seat_affordance.is_none());
        assert!(obs_patient_bed.world_pos.abs_diff_eq(expected_pos, 1e-5));
        assert!((obs_patient_bed.yaw_rad - expected_yaw).abs() < 1e-5);

        // 2. Hospital patient upright/ambulatory -> clinical gown + PatientFigure eligibility preserved.
        let standing_patient = mk_resident(
            702,
            "Patient",
            InteriorUse::Clinical,
            Activity::Waiting,
            Some(bed_slot),
            None,
            None,
        );
        let obs_patient_up = build_observed_living_resident(
            &world,
            BuildingKind::Hospital,
            &standing_patient,
            head_pos,
            true,
            None,
            &[],
            true,
        );
        assert!(obs_patient_up.is_patient);
        assert!(obs_patient_up.wardrobe_override.is_some());
        assert!(!obs_patient_up.sleeping);
        assert!(!obs_patient_up.working);
        assert_ne!(obs_patient_up.posture, ActorPosture::SupineBed);

        // 3. Hotel guest with `resting_at.is_some()` on lower inn mattress -> SupineBed, non-patient.
        let resting_guest = mk_resident(
            703,
            "Guest",
            InteriorUse::Domestic,
            Activity::Resting,
            None,
            Some(bed_slot),
            Some(bed_slot),
        );
        let obs_guest = build_observed_living_resident(
            &world,
            BuildingKind::Hotel,
            &resting_guest,
            head_pos,
            false,
            Some(inn_bed),
            &[],
            true,
        );
        let h_guest = crate::character_cast::living_height_scale(obs_guest.dna.seed);
        let (expected_inn_pos, expected_inn_yaw) = inn_bed.supine_cc0_pose(h_guest);
        assert!(!obs_guest.is_patient);
        assert!(obs_guest.wardrobe_override.is_none());
        assert!(obs_guest.sleeping);
        assert_eq!(obs_guest.posture, ActorPosture::SupineBed);
        assert_eq!(obs_guest.held_prop, ActorHeldProp::None);
        assert!(obs_guest.world_pos.abs_diff_eq(expected_inn_pos, 1e-5));
        assert!((obs_guest.yaw_rad - expected_inn_yaw).abs() < 1e-5);

        // 4. Domestic sleeper (`resting_at.is_some()`, no 2-tile bedside::Mattress) elevates to Bed SDF.
        let domestic_bed_sdf = FurnAffordanceSDF::for_kind(
            FurnKind::Bed,
            [head_pt.x as f32, 0.0, head_pt.y as f32],
            0,
        );
        let upper_base = Vec3::new(0.0, FLOOR + 3.2, 0.0);
        let obs_domestic_sleep = build_observed_living_resident(
            &world,
            BuildingKind::House,
            &resting_guest,
            upper_base,
            false,
            None,
            &[(head_pt, domestic_bed_sdf.clone())],
            true,
        );
        let expected_dom_y = bedside::cc0_supine_root_y(
            upper_base.y + domestic_bed_sdf.seat_surface_y + 0.105,
            h_guest,
        );
        assert!(obs_domestic_sleep.sleeping);
        assert_eq!(obs_domestic_sleep.posture, ActorPosture::SupineBed);
        assert!((obs_domestic_sleep.world_pos.y - expected_dom_y).abs() < 1e-5);
    }

    #[test]
    fn inhabited_sync_routes_iso_archviz_and_proc_interior_with_zero_legacy_persons() {
        use crate::CameraMode;
        use crate::assembly_view::proc_interior::{ProcInteriorPreset, ProcInteriorShowcaseConfig};
        use crate::character_cast::{LivingResidentCastBridge, PickableResidentId};

        let seed = 191;
        let version = worldgen::regional::BANK_BRANCH_REGION_GENERATOR_VERSION;
        let region = RegionalWorld::with_version(seed, version).unwrap();
        let spawn_pt = region
            .bank_branches()
            .find(|b| {
                b.level == 0
                    && b.waiting_sofa.is_some()
                    && region.tile(b.customer).terrain == Terrain::Floor
            })
            .expect("grade bank with waiting sofa")
            .customer;
        let mut world = Sandbox::from_region_at(region, spawn_pt).unwrap();
        world.advance_inhabitants();
        assert!(
            !world.inhabitants().is_empty(),
            "populated grade bank should have active residents"
        );

        let mut app = App::new();
        app.add_plugins(bevy::MinimalPlugins.set(bevy::app::ScheduleRunnerPlugin::run_once()));
        crate::ensure_headless_primitives(&mut app);
        app.init_asset::<surfaces::FacadeGlassMaterial>();
        app.init_resource::<ActiveStoreyView>();
        app.init_resource::<CharacterAssetPool>();
        app.init_resource::<LivingResidentCastBridge>();
        app.add_message::<crate::footfall_audio::ResidentFootfall>();
        app.insert_resource(Expedition::test_instance(world));
        app.add_systems(Startup, enable);
        app.add_systems(Update, sync);

        let modes = [
            ("ISO", CameraMode::Orthographic, None),
            ("ArchViz", CameraMode::ArchVizPerspective, None),
            (
                "ProcInterior",
                CameraMode::ArchVizPerspective,
                Some(ProcInteriorShowcaseConfig {
                    preset: ProcInteriorPreset::AtelierEmporium,
                    anchor: spawn_pt,
                    base_y: 0.0,
                }),
            ),
        ];
        for (label, mode, proc_interior) in modes {
            {
                let mut exp = app.world_mut().resource_mut::<Expedition>();
                exp.camera_mode = mode;
                exp.proc_interior = proc_interior;
                exp.view_restore_epoch = exp.view_restore_epoch.wrapping_add(1);
            }
            app.update();

            let bridge = app.world().resource::<LivingResidentCastBridge>();
            assert!(
                bridge.active,
                "{label}: LivingResidentCastBridge must be active"
            );
            assert!(
                !bridge.residents.is_empty(),
                "{label}: observed indoor residents must bridge to CC0 v3"
            );

            let mut pickable_q = app
                .world_mut()
                .query_filtered::<Entity, With<PickableResidentId>>();
            let legacy_pickables = pickable_q.iter(app.world()).count();
            assert_eq!(
                legacy_pickables, 0,
                "{label}: inhabited::sync must spawn 0 hidden parallel figure::Person entities"
            );
            let mut patient_q = app
                .world_mut()
                .query_filtered::<Entity, With<PatientFigure>>();
            let legacy_patients = patient_q.iter(app.world()).count();
            assert_eq!(
                legacy_patients, 0,
                "{label}: inhabited::sync must spawn 0 parallel legacy PatientFigure entities"
            );
            let pool = app.world().resource::<CharacterAssetPool>();
            assert_eq!(
                pool.archetype_mesh_count(),
                0,
                "{label}: zero legacy archetype meshes built when CC0 bridge owns residents"
            );
            assert_eq!(
                pool.palette_material_count(),
                0,
                "{label}: zero legacy palette materials built when CC0 bridge owns residents"
            );
        }

        let src = include_str!("inhabited.rs");
        assert!(
            !src.contains(concat!("Fabrics::", "load")),
            "inhabited.rs must not eagerly load legacy resident fabric KTX2 textures"
        );
        assert!(
            !src.contains(concat!("kits/surfaces/", "person-")),
            "inhabited.rs must not reference retired resident surface KTX2 textures"
        );
    }
}
