//! View asset handles, kit model lookups, and procedural prop fallbacks.
use super::*;

/// Marks a scene only after its instance has replaced the procedural fallback.
#[derive(Component)]
pub struct ImportedProp(pub Role);

#[derive(Component)]
pub struct ProceduralProp(pub Role, pub Vec3);

#[derive(Clone)]
pub(crate) struct ChunkBuildConfig {
    pub(super) kit: Kit,
    pub(super) live: bool,
    pub(super) uses_native_canopy: bool,
    pub(super) dressing_index: Arc<dressing::Index>,
}

#[derive(Resource)]
pub struct ViewAssets {
    pub(super) dressing_index: Arc<dressing::Index>,
    pub(super) prints: dressing::Prints,
    pub(super) street_vehicles: parking::StreetVehicles,
    pub(super) emergency: emergency::Models,
    pub(super) tract_trade: tract_trade::Models,
    pub(super) highstreet: highstreet_facade::Models,
    pub(super) works_loading: work_block::loading::Models,
    pub(super) market_receiving: market_receiving::Models,
    pub(super) preserves: preserves_market::Models,
    pub(super) gallery_exteriors: [Handle<WorldAsset>; 2],
    pub(super) panes: hotel::windows::PaneMaterials,
    pub(super) hotel_diffuser: Handle<StandardMaterial>,
    pub(crate) lamp_bulb: Handle<StandardMaterial>,
    pub(super) sku_atlas_material: Handle<StandardMaterial>,
    pub kit: Kit,
    pub(super) material: Handle<StandardMaterial>,
    pub(super) spray: Handle<StandardMaterial>,
    pub(super) live: Option<inhabited::LiveAssets>,
    pub(super) models: Vec<(Role, Handle<WorldAsset>)>,
}

impl ChunkBuildConfig {
    pub(super) fn furnishings<'a>(
        &'a self,
        world: &'a Sandbox,
        building: &'a BuildingPlan,
    ) -> Furnishings<'a> {
        Furnishings {
            kit: &self.kit,
            live: self.live,
            school: self.live.then(|| design::school(world, building.id)),
            venue: public_venue::Venue::for_building(building),
            clinical: inhabited::stock::ReserveFloor::grade(world, building),
            dressing: dressing::Binding::with_index(
                &self.dressing_index,
                self.live,
                world,
                building,
            ),
            workshop: self.live && workshop_equipment::enabled(world, building),
        }
    }
}

impl ViewAssets {
    #[cfg(test)]
    pub(in crate::assembly_view) fn for_tests() -> Self {
        Self {
            market_receiving: market_receiving::Models::test_assets(),
            dressing_index: default(),
            prints: default(),
            street_vehicles: default(),
            emergency: default(),
            tract_trade: default(),
            highstreet: default(),
            works_loading: default(),
            preserves: default(),
            gallery_exteriors: default(),
            panes: default(),
            hotel_diffuser: default(),
            lamp_bulb: default(),
            sku_atlas_material: default(),
            kit: default(),
            material: default(),
            spray: default(),
            live: None,
            models: Vec::new(),
        }
    }

    pub(crate) fn chunk_config(&self) -> ChunkBuildConfig {
        ChunkBuildConfig {
            kit: self.kit.clone(),
            live: self.live.is_some(),
            uses_native_canopy: self.uses_native_canopy(),
            dressing_index: Arc::clone(&self.dressing_index),
        }
    }

    pub(super) fn uses_native_canopy(&self) -> bool {
        self.live.is_some() && self.kit.style(Role::Tree).model.is_none()
    }

    pub(super) fn furnishings<'a>(
        &'a self,
        world: &'a Sandbox,
        building: &'a BuildingPlan,
    ) -> Furnishings<'a> {
        Furnishings {
            kit: &self.kit,
            live: self.live.is_some(),
            school: self
                .live
                .as_ref()
                .map(|_| design::school(world, building.id)),
            venue: public_venue::Venue::for_building(building),
            clinical: inhabited::stock::ReserveFloor::grade(world, building),
            dressing: dressing::Binding::new(self, world, building),
            workshop: self.live.is_some() && workshop_equipment::enabled(world, building),
        }
    }

    pub fn new(
        kit: &Kit,
        materials: &mut Assets<StandardMaterial>,
        asset_server: &AssetServer,
    ) -> Self {
        let models = kit
            .models()
            .map(|(role, path)| {
                (
                    role,
                    asset_server.load(GltfAssetLabel::Scene(0).from_asset(path.to_owned())),
                )
            })
            .collect();

        Self {
            kit: kit.clone(),
            street_vehicles: parking::StreetVehicles::load(asset_server),
            emergency: emergency::Models::load(asset_server),
            tract_trade: tract_trade::Models::load(asset_server),
            highstreet: highstreet_facade::Models::load(asset_server),
            works_loading: work_block::loading::Models::load(asset_server, kit.fixture_tier),
            market_receiving: market_receiving::Models::load(asset_server),
            preserves: preserves_market::Models::load(asset_server),
            gallery_exteriors: ["gallery-ficus", "gallery-litter-bin"].map(|name| {
                asset_server
                    .load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/{name}.glb")))
            }),
            dressing_index: default(),
            prints: dressing::Prints::load(asset_server, materials),
            panes: hotel::windows::PaneMaterials::new(materials, kit),
            hotel_diffuser: materials.add(StandardMaterial {
                base_color: Color::WHITE,
                emissive: LinearRgba::rgb(0.55, 0.49, 0.40),
                perceptual_roughness: 0.72,
                ..default()
            }),
            lamp_bulb: materials.add(StandardMaterial {
                base_color: Color::srgb(0.95, 0.88, 0.72),
                emissive: LinearRgba::BLACK,
                perceptual_roughness: 0.22,
                ..default()
            }),
            sku_atlas_material: sku_atlas::build_sku_atlas_material(asset_server, materials),
            live: None,
            spray: materials.add(StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.24,
                reflectance: 0.37,
                ..default()
            }),
            material: materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.92,
                reflectance: 0.18,
                ..default()
            }),
            models,
        }
    }

    pub(super) fn model(&self, role: Role) -> Option<Handle<WorldAsset>> {
        self.models
            .iter()
            .find(|(candidate, _)| *candidate == role)
            .map(|(_, model)| model.clone())
    }
}

#[derive(Clone, Copy)]
pub(super) struct ModelPlacement {
    pub(super) role: Role,
    pub(super) origin: Vec3,
    pub(super) rotation: Quat,
    pub(super) scale: f32,
}

pub(super) struct ImportedFixture {
    pub(super) path: &'static str,
    pub(super) pose: Transform,
}

pub(super) fn attach_imports(
    commands: &mut Commands,
    parent: Entity,
    placements: Vec<ImportedFixture>,
) {
    if placements.is_empty() {
        return;
    }
    commands.queue(move |world: &mut World| {
        if world.get_entity(parent).is_err() {
            return;
        }
        for placement in placements {
            let Some(server) = world.get_resource::<AssetServer>() else {
                return;
            };
            let model = server.load(GltfAssetLabel::Scene(0).from_asset(placement.path));
            let mut ent = world.spawn((
                WorldAssetRoot(model),
                super::mesh_lod::ImportLodPath(placement.path),
                placement.pose,
                Visibility::Inherited,
                ChildOf(parent),
            ));
            if placement.path == super::third_places::PLAZA_LINDEN_TREE_PATH {
                ent.insert(super::canopy::SightlineTreeRoot {
                    radius: 1.45,
                    bottom: -0.25,
                    top: 6.4,
                });
            }
        }
    });
}

pub(super) fn fixture_role(role: PropRole) -> Role {
    match role {
        PropRole::Cot => Role::Cot,
        PropRole::Table => Role::Table,
        PropRole::Chair => Role::Chair,
        PropRole::Shelf => Role::Shelf,
        PropRole::PottedFicus => Role::Tree,
        PropRole::Counter
        | PropRole::LitterBin
        | PropRole::DepositBox
        | PropRole::CinemaScreen
        | PropRole::FilmProjector
        | PropRole::BedFoot
        | PropRole::MachineFrame
        | PropRole::TextileMachine
        | PropRole::WoodMachine
        | PropRole::FoodMachine
        | PropRole::MetalMachine => Role::Counter,
        PropRole::Lamp => Role::Lamp,
    }
}

pub(super) fn append_static_fixture(
    batch: &mut Batch,
    assets: &ViewAssets,
    placement: ModelPlacement,
    lod: Lod,
) -> bool {
    if matches!(
        placement.role,
        Role::CourtyardCondenser | Role::MarketCrates | Role::WallPrint | Role::ParlorRug
    ) || (lod == Lod::Near && assets.model(placement.role).is_some())
    {
        return false;
    }
    let style = assets.kit.style(placement.role);
    if placement.role == Role::Tree {
        tree(batch, placement, style, lod);
    } else {
        fixture_mesh(batch, placement, style, assets.live.is_none());
    }
    true
}

pub(super) fn spawn_fixture(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    parent: Entity,
    placement: ModelPlacement,
    lod: Lod,
) {
    let style = assets.kit.style(placement.role);
    let mut shape = Batch::default();
    if placement.role == Role::Tree {
        tree(&mut shape, placement, style, lod);
    } else {
        fixture_mesh(&mut shape, placement, style, assets.live.is_none());
    }
    let fallback = shape.spawn(commands, meshes, assets, parent);
    if matches!(
        placement.role,
        Role::CourtyardCondenser | Role::MarketCrates | Role::WallPrint | Role::ParlorRug
    ) && let Some(entity) = fallback
    {
        commands
            .entity(entity)
            .insert(ProceduralProp(placement.role, placement.origin));
    }
    if lod == Lod::Near
        && let (Some(fallback), Some(model)) = (fallback, assets.model(placement.role))
    {
        commands
            .spawn((
                WorldAssetRoot(model),
                Transform::from_translation(placement.origin)
                    .with_rotation(placement.rotation)
                    .with_scale(Vec3::splat(placement.scale)),
                Visibility::Inherited,
                ChildOf(parent),
            ))
            .observe(
                move |ready: On<WorldInstanceReady>, mut commands: Commands| {
                    commands.entity(fallback).try_insert(Visibility::Hidden);
                    commands
                        .entity(ready.entity)
                        .try_insert(ImportedProp(placement.role));
                },
            );
    }
}

pub(super) fn tree(batch: &mut Batch, placement: ModelPlacement, style: &Style, lod: Lod) {
    let size = Vec3::from_array(style.size) * placement.scale;
    let base = placement.origin;
    let leaves = color(style.color, 1.0);
    let bark = color(style.accent, 0.74);
    let trunk = Vec3::new(size.x * 0.13, size.y * 0.67, size.z * 0.13);
    batch.box_at(base + Vec3::Y * trunk.y * 0.5, trunk, bark);

    let top = if lod == Lod::Near && matches!(style.variant, Variant::Planked) {
        0.11
    } else {
        0.48
    };
    let canopy = base + Vec3::Y * (size.y * 0.28);
    if lod == Lod::Far {
        batch.tapered(
            canopy,
            Vec3::new(size.x, size.y * 0.72, size.z),
            top,
            leaves,
        );
    } else {
        batch.tapered(
            canopy,
            Vec3::new(size.x, size.y * 0.51, size.z),
            top,
            leaves,
        );
        batch.tapered(
            base + Vec3::Y * (size.y * 0.61),
            Vec3::new(size.x * 0.73, size.y * 0.39, size.z * 0.77),
            top * 0.70,
            color(style.color, 1.16),
        );
    }
}

pub(super) fn fixture(batch: &mut Batch, placement: ModelPlacement, style: &Style) {
    fixture_mesh(batch, placement, style, true);
}

pub(super) fn fixture_mesh(
    batch: &mut Batch,
    placement: ModelPlacement,
    style: &Style,
    fixed_goods: bool,
) {
    let size = Vec3::from_array(style.size) * placement.scale;
    let body = color(style.color, 1.0);
    let trim = color(style.accent, 1.0);
    let rotation = placement.rotation;
    let mut piece = |center: Vec3, fractions: Vec3, tint| {
        batch.oriented_box(
            placement.origin + rotation * (center * size),
            fractions * size,
            rotation,
            tint,
        );
    };
    let mut legs = |top, footprint: f32, thickness, color| {
        for x in [-footprint, footprint] {
            for z in [-footprint, footprint] {
                piece(
                    Vec3::new(x, top * 0.5, z),
                    Vec3::new(thickness, top, thickness),
                    color,
                );
            }
        }
    };

    match placement.role {
        Role::Cot | Role::WardBed | Role::OpenWardBed | Role::ExamTable => {
            legs(0.53, 0.40, 0.10, trim);
            piece(Vec3::new(0.0, 0.61, 0.0), Vec3::new(1.0, 0.19, 1.0), trim);
            piece(Vec3::new(0.0, 0.79, 0.0), Vec3::new(0.90, 0.21, 0.95), body);
            piece(
                Vec3::new(0.0, 0.94, -0.28),
                Vec3::new(0.64, 0.12, 0.26),
                color(style.accent, 1.30),
            );
        }
        Role::Table | Role::EndTable | Role::BedsideTable => {
            let leg = if style.variant == Variant::Ribbed {
                0.09
            } else {
                0.15
            };
            legs(0.86, 0.39, leg, trim);
            piece(Vec3::new(0.0, 0.91, 0.0), Vec3::new(1.0, 0.18, 1.0), body);
            if style.variant == Variant::Ribbed {
                piece(
                    Vec3::new(0.0, 1.012, 0.12),
                    Vec3::new(0.70, 0.025, 0.30),
                    trim,
                );
            }
        }
        Role::Chair | Role::DiningChair | Role::Armchair | Role::MedicalStool => {
            legs(0.45, 0.39, 0.14, trim);
            piece(Vec3::new(0.0, 0.48, 0.0), Vec3::new(0.98, 0.13, 1.0), body);
            piece(
                Vec3::new(0.0, 0.77, 0.42),
                Vec3::new(0.84, 0.46, 0.14),
                trim,
            );
        }
        Role::Shelf => {
            for side in [-0.43, 0.43] {
                piece(Vec3::new(side, 0.50, 0.0), Vec3::new(0.14, 1.0, 1.0), trim);
            }
            for height in [0.12, 0.52, 0.93] {
                piece(
                    Vec3::new(0.0, height, 0.0),
                    Vec3::new(1.0, 0.11, 0.99),
                    body,
                );
            }
            if !fixed_goods {
                return;
            }
            piece(
                Vec3::new(-0.19, 0.26, 0.06),
                Vec3::new(0.30, 0.17, 0.61),
                color(style.accent, 1.25),
            );
            piece(
                Vec3::new(0.21, 0.69, 0.02),
                Vec3::new(0.30, 0.22, 0.70),
                color(style.accent, 1.14),
            );
        }
        Role::Counter => {
            piece(Vec3::new(0.0, 0.47, 0.0), Vec3::new(0.91, 0.93, 0.91), body);
            piece(Vec3::new(0.0, 0.94, 0.0), Vec3::new(1.0, 0.12, 1.0), trim);
            for height in [0.42, 0.70] {
                piece(
                    Vec3::new(0.0, height, -0.47),
                    Vec3::new(0.64, 0.045, 0.09),
                    trim,
                );
            }
        }
        Role::Lamp => {
            piece(Vec3::new(0.0, 0.06, 0.0), Vec3::new(0.83, 0.12, 0.83), trim);
            piece(Vec3::new(0.0, 0.52, 0.0), Vec3::new(0.15, 0.91, 0.15), trim);
            piece(Vec3::new(0.0, 0.79, 0.0), Vec3::new(1.0, 0.36, 1.0), body);
        }
        Role::Relay => {
            piece(Vec3::new(0.0, 0.15, 0.0), Vec3::new(1.0, 0.30, 1.0), trim);
            piece(Vec3::new(0.0, 0.59, 0.0), Vec3::new(0.54, 0.71, 0.59), body);
            piece(Vec3::new(0.0, 0.93, 0.0), Vec3::new(0.68, 0.13, 0.71), trim);
            piece(
                Vec3::new(0.0, 0.71, -0.31),
                Vec3::new(0.32, 0.13, 0.045),
                color([0.29, 0.78, 0.58], 1.16),
            );
        }
        Role::CourtyardCondenser => {
            piece(Vec3::new(0., 0.50, 0.), Vec3::new(1., 0.91, 0.93), body);
            for y in 0..7 {
                piece(
                    Vec3::new(-0.09, 0.21 + 0.087 * y as f32, 0.472),
                    Vec3::new(0.64, 0.039, 0.055),
                    trim,
                );
            }
            for side in [-0.32, 0.32] {
                piece(Vec3::new(side, 0.036, 0.), Vec3::new(0.10, 0.072, 1.), trim);
            }
        }
        Role::MarketCrates => {
            for story in 0..2 {
                let y = story as f32 * 0.49;
                piece(Vec3::new(0., y + 0.035, 0.), Vec3::new(1., 0.07, 1.), trim);
                for side in [-0.45, 0.45] {
                    for slat in [0.14, 0.32] {
                        piece(
                            Vec3::new(0., y + slat, side),
                            Vec3::new(1., 0.13, 0.10),
                            body,
                        );
                        piece(
                            Vec3::new(side, y + slat, 0.),
                            Vec3::new(0.10, 0.13, 1.),
                            body,
                        );
                    }
                }
            }
        }
        Role::PrivacyTrack | Role::WardDivider => {
            let shared = placement.role == Role::WardDivider;
            let depth = if shared { 0. } else { 0.422 };
            // The rail is set back behind the mattress in both the mesh and its LOD.
            let at = placement.origin + rotation * Vec3::new(0., 2.15, depth);
            batch.oriented_box(at, Vec3::new(1.67, 0.043, 0.044), rotation, trim);
            let cloth = if shared { 1.48 } else { 0.62 };
            let at =
                placement.origin + rotation * Vec3::new(-0.78 + cloth * 0.5, 1.21, depth - 0.013);
            batch.oriented_box(at, Vec3::new(cloth, 1.70, 0.05), rotation, body);
        }
        Role::ParlorRug => {
            piece(Vec3::new(0., 0.4, 0.), Vec3::new(1., 0.8, 1.), body);
            piece(Vec3::new(0., 0.9, 0.), Vec3::new(0.89, 0.2, 0.85), trim);
        }
        Role::WallPrint => {
            piece(
                Vec3::new(0., 0.50, 0.),
                Vec3::new(1., 1., 1.),
                color([0.30, 0.22, 0.15], 1.),
            );
            piece(
                Vec3::new(0., 0.50, 0.57),
                Vec3::new(0.94, 0.92, 0.18),
                color([0.88, 0.84, 0.73], 1.),
            );
            for (y, h, rgb) in [
                (0.65, 0.22, [0.66, 0.74, 0.71]),
                (0.48, 0.13, [0.78, 0.48, 0.29]),
                (0.32, 0.21, [0.23, 0.43, 0.43]),
            ] {
                piece(
                    Vec3::new(0., y, 0.73),
                    Vec3::new(0.74, h, 0.13),
                    color(rgb, 1.),
                );
            }
        }
        _ => unreachable!("fixture placement has a structure or furniture role"),
    }
}
