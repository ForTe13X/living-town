//! Current-room goods and residents are projections of the sandbox inventories and schedules.
use super::*;
use crate::{ActiveStoreyView, Expedition, StoreySceneKey};
use sandbox_world::stock::StockContainer;
use std::collections::BTreeMap;
use worldgen::furnishing::dressing::{DressingKind, RoomDressing};

/// Identity of a visible patient rig, used by the native observation camera.
#[derive(Component)]
pub(crate) struct PatientFigure(pub(crate) u64);

#[path = "inhabited/bedside.rs"]
mod bedside;
#[path = "inhabited/figure.rs"]
mod figure;
pub use figure::{CharacterAssetPool, MAX_CHARACTER_ARCHETYPES};
pub(crate) use figure::{
    CharacterPaletteMaterial, PorterParts, install_palette_material, outfit_palette, skin,
};
#[path = "inhabited/machine_motion.rs"]
mod machine_motion;
#[path = "inhabited/metalworking.rs"]
mod metalworking;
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
            base_color_texture: Some(server.load(weathering::prefer_ktx2(
                "kits/surfaces/kettle-vapour-Diffuse.ktx2",
                "kits/surfaces/kettle-vapour.png",
            ))),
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
            .then(|| figure::Fabrics::load(&server, &mut materials)),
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
    upgraded_v35: std::collections::BTreeSet<u64>,
    was_archviz_v35: bool,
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
    let Some(section) = section else {
        scene.upgraded_v35.clear();
        if let Some(ref mut bridge) = living_cast {
            bridge.active = false;
            bridge.residents.clear();
        }
        return;
    };
    let kind = world
        .active_building_kind()
        .expect("active section has a building");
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

            if let Some(stock::FittedTop::Pottery(surface)) = scene.lounge_trays.get(&at) {
                let transform = Transform::from_translation(section.base(at, kind)).with_rotation(
                    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(container.facing)),
                );
                let parent = commands.spawn((transform, visibility(at.point))).id();
                pottery::goods(
                    &mut commands,
                    pottery_catalog.expect("signed pottery surface"),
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
    let use_v35_cast = expedition.is_archviz() && expedition.proc_interior.is_none();
    if scene.tick != Some(tick) || refresh_goods || scene.was_archviz_v35 != use_v35_cast {
        let mut previous = std::mem::take(&mut scene.people);
        let mut residents = world.inhabitants();
        let resident_binds = (world.generation_version()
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
        let mut observed: Vec<_> = residents
            .into_iter()
            .filter(|npc| section.observes(world, npc.at))
            .collect();
        observed.sort_by_key(|npc| {
            let dx = i64::from(npc.at.point.x) - i64::from(player_point.x);
            let dy = i64::from(npc.at.point.y) - i64::from(player_point.y);
            (dx * dx + dy * dy, npc.id)
        });
        scene.upgraded_v35.clear();
        let mut bridged_residents = Vec::new();
        // Collect `FurnAffordanceSDF`s for the active building floor (plus domestic/activity/transit
        // categories) so `zeroclip_v14` & WGPU OGC cloth/hair collide cleanly against every seat,
        // table, bench, desk, counter, bed, and transit shelter!
        let floor_furn_sdfs = collect_floor_furn_sdfs(world, section, kind);
        for resident in observed
            .into_iter()
            .take(super::crowd::MAX_LOD0_HERO_ENTITIES)
        {
            if next_tick
                && let Some(old) = previous.get(&resident.id)
                && let Some(cue) =
                    crate::footfall_audio::household_step(world, &resident, old.at, || {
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
            if use_v35_cast && !patient && resident.resting_at.is_none() {
                use sandbox_world::{
                    inhabitants::Activity,
                    resident_dna::{DNA_REFERENCE_YEAR, ResidentDNA},
                    site_cast_sim::ActorPosture,
                };
                if kind == BuildingKind::Shop
                    && resident.at.level == 0
                    && resident.seated_at.is_none()
                {
                    pos.y += super::room_floors::FINISH_HEIGHT;
                }
                scene.upgraded_v35.insert(resident.id);
                let yaw_rad = std::f32::consts::PI - FRAC_PI_2 * f32::from(resident.facing);
                let dna = resident.dna.unwrap_or_else(|| {
                    ResidentDNA::from_resident(
                        resident.id,
                        DNA_REFERENCE_YEAR.saturating_sub(u16::from(resident.age_years)),
                        (resident.id % 12) as u8,
                        resident.occupation,
                        resident.interior_use,
                        resident.temperament,
                        resident.appearance,
                    )
                });
                let seat_pt = resident
                    .seated_at
                    .or(resident.assigned_seat)
                    .or(resident.home_activity_fixture);
                let seat_affordance = seat_pt.and_then(|sp| {
                    floor_furn_sdfs
                        .iter()
                        .find(|(pt, _)| *pt == sp.point)
                        .map(|(_, sdf)| sdf.clone())
                });
                let nearby_furn_sdfs = build_nearby_furn_sdfs(&floor_furn_sdfs, resident.at.point);
                bridged_residents.push(crate::character_cast::ObservedLivingResident {
                    resident_id: resident.id,
                    dna,
                    // A station assignment alone cannot tell the animation
                    // which object to lift. An empty-handed clerk watches
                    // the counter between jobs. Keep the laden, seated and
                    // actual transaction poses on their respective paths.
                    posture: if kind == BuildingKind::Shop
                        && resident.seated_at.is_none()
                        && resident.carrying.is_none()
                        && matches!(
                            resident.activity,
                            Activity::Eating | Activity::Waiting | Activity::Working
                        ) {
                        ActorPosture::IdleRelaxed
                    } else {
                        ActorPosture::from_resident_context(
                            resident.activity,
                            resident.seated_at.is_some(),
                            resident.carrying.is_some(),
                            resident.interior_use,
                            resident.id,
                        )
                    },
                    world_pos: pos,
                    yaw_rad,
                    phase_offset_s: (resident.appearance & 31) as f32 * 0.11,
                    visible: visibility(resident.at.point) != Visibility::Hidden,
                    working: resident.activity == Activity::Working,
                    seat_affordance,
                    nearby_furn_sdfs,
                });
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
            person.rest_on(bedside::Mattress::occupied(
                world, &section, &resident, kind,
            ));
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
            bridge.active = use_v35_cast;
            bridge.residents = bridged_residents;
        }
        scene.tick = Some(tick);
        scene.was_archviz_v35 = use_v35_cast;
    }
    for machine in &mut scene.machinery {
        machine.animate(time.delta_secs(), &mut transforms, &mut visibilities);
    }
    for (at, (_, entity)) in &scene.goods {
        if let Ok(mut current) = visibilities.get_mut(*entity) {
            current.set_if_neq(visibility(at.point));
        }
    }
    let Scene {
        people,
        upgraded_v35,
        ..
    } = &mut *scene;
    for (&id, person) in people.iter_mut() {
        if upgraded_v35.contains(&id) {
            if let Ok(mut current) = visibilities.get_mut(person.root) {
                current.set_if_neq(Visibility::Hidden);
            }
        } else {
            if let Ok(mut current) = visibilities.get_mut(person.root) {
                current.set_if_neq(visibility(person.at));
            }
            person.animate(time.delta_secs(), &mut transforms);
        }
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
    use worldgen::furnishing::affordance::{
        affordance_for_activity_role, affordance_for_domestic_role, affordance_for_prop_slot,
        affordance_for_transit_seat,
    };

    let mut out = Vec::new();
    let origin_pt = section.origin;

    if let Some(plan) = world.active_building_plan() {
        let props = plan
            .resolved_storeys
            .as_ref()
            .and_then(|s| s.floor(section.level))
            .map(|f| f.props.as_slice())
            .unwrap_or(plan.props.as_slice());
        for &slot in props {
            let room = plan
                .room_tiles
                .iter()
                .find(|&&(p, _)| p == slot.point)
                .map_or(worldgen::RoomKind::Circulation, |&(_, r)| r);
            if let Some(sdf) = affordance_for_prop_slot(slot, room) {
                let floor_y = section
                    .base(
                        StoreyPosition {
                            point: slot.point,
                            level: section.level,
                        },
                        kind,
                    )
                    .y;
                out.push((
                    slot.point,
                    sdf.translated([-(origin_pt.x as f32), floor_y, -(origin_pt.y as f32)]),
                ));
            }
        }

        for room in plan.domestic_rooms(section.level) {
            for fix in &room.fixtures {
                if let Some(sdf) = affordance_for_domestic_role(fix.role, fix.point, fix.facing) {
                    let floor_y = section
                        .base(
                            StoreyPosition {
                                point: fix.point,
                                level: section.level,
                            },
                            kind,
                        )
                        .y;
                    out.push((
                        fix.point,
                        sdf.translated([-(origin_pt.x as f32), floor_y, -(origin_pt.y as f32)]),
                    ));
                }
            }
        }

        for group in worldgen::furnishing::activity::activity_groups(plan, section.level) {
            for fix in &group.fixtures {
                if let Some(sdf) = affordance_for_activity_role(fix.role, fix.point, fix.facing) {
                    let floor_y = section
                        .base(
                            StoreyPosition {
                                point: fix.point,
                                level: section.level,
                            },
                            kind,
                        )
                        .y;
                    out.push((
                        fix.point,
                        sdf.translated([-(origin_pt.x as f32), floor_y, -(origin_pt.y as f32)]),
                    ));
                }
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
}
