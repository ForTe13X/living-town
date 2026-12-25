//! Metre-scaled material scans on authored exterior faces and terrain.
use super::*;
use bevy::{
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    render::{
        render_resource::{
            AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
        },
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use worldgen::regional::GROUNDED_NATURE_REGION_GENERATOR_VERSION;

#[derive(ShaderType, Clone, Debug)]
pub(crate) struct WaterParams {
    pub deep_color: Vec4,
    pub shallow_color: Vec4,
    pub flow_params: Vec4,
    pub wave_params: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct WaterExt {
    #[uniform(100)]
    pub water: WaterParams,
    #[texture(101)]
    #[sampler(102)]
    pub water_normal_map: Handle<Image>,
}

impl MaterialExtension for WaterExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/water.wesl".into()
    }
}

pub(crate) type WaterMaterial = ExtendedMaterial<StandardMaterial, WaterExt>;

#[derive(ShaderType, Clone, Debug)]
pub(crate) struct FacadeGlassParams {
    pub interior_params: Vec4,
    pub reflection_params: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct FacadeGlassExt {
    #[uniform(100)]
    pub glass: FacadeGlassParams,
}

impl MaterialExtension for FacadeGlassExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/facade_glass.wesl".into()
    }
}

pub(crate) type FacadeGlassMaterial = ExtendedMaterial<StandardMaterial, FacadeGlassExt>;

#[derive(ShaderType, Clone, Debug)]
pub(crate) struct ParallaxCityFacadeParams {
    /// Matched L1/L3 room wall color (linear RGB) + occupancy warmth in `.w`.
    pub interior_rgba: Vec4,
    /// `.x` = room depth, `.y` = mullion style (`1`=Haussmann, `2`=Machiya),
    /// `.z` = Bayer `4×4` L1->L2 dither fade `[0..1]`, `.w` = warm night glow.
    pub room_params: Vec4,
    /// `.rgb` = twilight/sky Fresnel tint, `.w` = Fresnel `F0` (`0.04..0.12`).
    pub sky_fresnel: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct ParallaxCityFacadeExt {
    #[uniform(100)]
    pub vs1: ParallaxCityFacadeParams,
}

impl MaterialExtension for ParallaxCityFacadeExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/parallax_city_facade.wesl".into()
    }
}

pub(crate) type ParallaxCityFacadeMaterial =
    ExtendedMaterial<StandardMaterial, ParallaxCityFacadeExt>;

/// `v33` Report 48 Layer 3 Bimodal Patchy Rain-Puddle Wetness Uniforms (`patchy_wetness.wesl`).
#[derive(ShaderType, Clone, Debug)]
pub(crate) struct PatchyWetnessParams {
    /// `.x` = wetness `[0..1]`, `.y` = puddle threshold (`0.50..0.64`), `.z` = noise freq (`0.34`), `.w` = puddle albedo dark mult (`0.40`).
    pub wet_params: Vec4,
    /// `.x` = puddle roughness (`0.022`), `.y` = damp stone min roughness (`0.30`), `.z` = Fresnel tint boost (`0.26`), `.w` = rain ripple strength (`0.014`).
    pub specular_params: Vec4,
    /// `.rgb` = marquee/sky Fresnel grazing reflection tint, `.a` = crevice depth weight (`0.42`).
    pub reflect_tint: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct PatchyWetnessExt {
    #[uniform(100)]
    pub wet: PatchyWetnessParams,
    #[texture(101)]
    #[sampler(102)]
    pub depth_tex: Handle<Image>,
}

impl MaterialExtension for PatchyWetnessExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/patchy_wetness.wesl".into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        "shaders/patchy_wetness.wesl".into()
    }
}

pub(crate) type PatchyWetnessMaterial = ExtendedMaterial<StandardMaterial, PatchyWetnessExt>;

/// Live world-surface bimodal patchy rain-puddle material extension bound directly to
/// `Ring1ContinuumState::cells_buffer` (`RING1_CONTINUUM_PUDDLES` in `patchy_wetness.wesl`)
/// so rain puddles, sky Fresnel mirror reflections, and live pedestrian/vehicle wake ripples
/// update in-place with zero chunk rebuilds.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct ContinuumPatchyWetnessExt {
    #[uniform(100)]
    pub wet: PatchyWetnessParams,
    #[texture(101)]
    #[sampler(102)]
    pub depth_tex: Handle<Image>,
    #[storage(103, read_only)]
    pub continuum_cells: Handle<ShaderBuffer>,
    #[uniform(104)]
    pub continuum_meta: super::continuum_field::ContinuumWaterMeta,
}

impl MaterialExtension for ContinuumPatchyWetnessExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/patchy_wetness.wesl".into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        "shaders/patchy_wetness.wesl".into()
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.shader_defs.push("RING1_CONTINUUM_PUDDLES".into());
        }
        Ok(())
    }
}

pub(crate) type ContinuumPatchyWetnessMaterial =
    ExtendedMaterial<StandardMaterial, ContinuumPatchyWetnessExt>;

/// `v34` World-Space Anti-Immaculate Facade Weathering & Patina Uniforms (`facade_weathering.wesl`).
#[derive(ShaderType, Clone, Debug)]
pub(crate) struct FacadeWeatheringParams {
    /// `.x` = base world_y, `.y` = dirt_skirt_height_m, `.z` = dirt_skirt_strength, `.w` = rain_streak_strength.
    pub skirt_and_streaks: Vec4,
    /// `.x` = macro_patina_strength, `.y` = macro_freq, `.z` = streak_horiz_freq, `.w` = damp_rough_shift.
    pub patina_params: Vec4,
    /// `.rgb` = grime/soot/rust bleed tint, `.a` = optional top cornice/rim soot height_m.
    pub grime_tint: Vec4,
    /// `.rgb` = warm mineral patina tint, `.a` = upward-facing ledge grime strength.
    pub mineral_tint: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct FacadeWeatheringExt {
    #[uniform(100)]
    pub weath: FacadeWeatheringParams,
}

impl MaterialExtension for FacadeWeatheringExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/facade_weathering.wesl".into()
    }
}

pub(crate) type FacadeWeatheringMaterial = ExtendedMaterial<StandardMaterial, FacadeWeatheringExt>;

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Surface {
    Asphalt,
    Concrete,
    Grass,
    LeafLitter,
    Soil,
    Gravel,
    Brick,
    RoofTile,
    Felt,
    Sheet,
    Water,
    PoolWater,
    Oak,
    Terrazzo,
    ShopConcrete,
    Carpet,
    Siding,
    StripBrick,
    Slate,
    Glass,
    ClinicalSheet,
    ClinicalPlaster,
    DisplayGlass,
    FacadeGlass,
    WashableWardPaint,
    CinemaCloth,
    AuditoriumPlaster,
    MillBrick,
    WorksBlock,
    BankCarpet,
    UpperLimewash,
    UpperWallpaper,
    UpperBoards,
    UpperFlowerStripe,
    FieldLoam,
    GardenMulch,
    GroundedLoam,
    GroundedBark,
    ParkSetts,
    LivingParquet,
    KitchenQuarry,
    FarmConcrete,
    LibraryReadingOak,
    LibraryStairLinoleum,
    FrontageBroomConcrete,
    BankAggregate,
    CinemaBlockParquet,
    CinemaAisleCarpet,
    GymMaple,
    GymMapleAcross,
    ShoulderGravel,
    YardGradedStone,
    YardSweptConcrete,
    YardDrainStone,
    YardGravelShoulder,
    CutTurf,
    DoorTimber,
    ResidentialLimestone,
    TowerDressedStone,
    ApartmentLobbyTerrazzo,
    CornerClaySetts,
    CompositionShingles,
    PaintedClapboard,
}
use Surface::*;

impl Surface {
    const ALL: [Self; 63] = [
        Asphalt,
        Concrete,
        Grass,
        LeafLitter,
        Soil,
        Gravel,
        Brick,
        RoofTile,
        Felt,
        Sheet,
        Water,
        PoolWater,
        Oak,
        Terrazzo,
        ShopConcrete,
        Carpet,
        Siding,
        StripBrick,
        Slate,
        Glass,
        ClinicalSheet,
        ClinicalPlaster,
        DisplayGlass,
        FacadeGlass,
        WashableWardPaint,
        CinemaCloth,
        AuditoriumPlaster,
        MillBrick,
        WorksBlock,
        BankCarpet,
        UpperLimewash,
        UpperWallpaper,
        UpperBoards,
        UpperFlowerStripe,
        FieldLoam,
        GardenMulch,
        GroundedLoam,
        GroundedBark,
        ParkSetts,
        LivingParquet,
        KitchenQuarry,
        FarmConcrete,
        LibraryReadingOak,
        LibraryStairLinoleum,
        FrontageBroomConcrete,
        BankAggregate,
        CinemaBlockParquet,
        CinemaAisleCarpet,
        GymMaple,
        GymMapleAcross,
        ShoulderGravel,
        YardGradedStone,
        YardSweptConcrete,
        YardDrainStone,
        YardGravelShoulder,
        CutTurf,
        DoorTimber,
        ResidentialLimestone,
        TowerDressedStone,
        ApartmentLobbyTerrazzo,
        CornerClaySetts,
        CompositionShingles,
        PaintedClapboard,
    ];

    fn scan(self) -> (&'static str, f64) {
        match self {
            Asphalt => ("asphalt_04", 4.04),
            Concrete => ("concrete_floor_02", 2.0),
            Grass => ("grass_ground", 2.51),
            CutTurf => ("regional-cut-turf", 2.5),
            LeafLitter => ("forest_floor", 2.14),
            Soil => ("brown_mud_dry", 1.3),
            FieldLoam => ("field-loam", 3.5),
            GardenMulch => ("garden-mulch", 2.4),
            GroundedLoam => ("grounded-loam", 6.25),
            GroundedBark => ("grounded-bark", 3.7),
            ParkSetts => ("park-setts", 1.35),
            ResidentialLimestone => ("residential-limestone", 1.70),
            TowerDressedStone => ("tower-dressed-stone", 1.25),
            ApartmentLobbyTerrazzo => ("apartment-lobby-terrazzo", 1.60),
            CornerClaySetts => ("corner-clay-setts", 1.60),
            LivingParquet => ("living128-parquet", 1.20),
            KitchenQuarry => ("kitchen129-quarry", 1.20),
            FarmConcrete => ("farm130-yard-concrete", 2.65),
            LibraryReadingOak => ("library138-reading-oak", 2.40),
            LibraryStairLinoleum => ("library138-stair-linoleum", 1.60),
            FrontageBroomConcrete => ("frontage139-broom-concrete", 2.15),
            BankAggregate => ("bank149-polished-aggregate", 1.80),
            CinemaBlockParquet => ("cinema150-block-parquet", 1.80),
            CinemaAisleCarpet => ("cinema150-aisle-carpet", 0.64),
            GymMaple | GymMapleAcross => ("recreation170-maple", 1.824),
            Gravel | ShoulderGravel => ("sandy_gravel", 2.1),
            YardGradedStone | YardGravelShoulder => ("yard-graded-stone", 2.0),
            YardSweptConcrete => ("yard-swept-concrete", 2.5),
            YardDrainStone => ("yard-drain-stone", 1.45),
            Brick => ("red_brick_03", 1.0),
            RoofTile => ("roof_tiles", 2.0),
            Felt => ("bitumen", 4.0),
            Sheet => ("box_profile_metal_sheet", 2.0),
            Water | PoolWater => ("water", 4.0),
            Oak => ("wood_floor", 1.7),
            DoorTimber => ("door-timber", 1.0),
            Terrazzo => ("terrazzo_tiles", 2.0),
            ShopConcrete => ("hangar_concrete_floor", 2.0),
            Siding => ("weathered_plank_siding", 1.57),
            StripBrick => ("exterior_wall_cladding_02", 1.99),
            Slate => ("roof_slates_02", 3.0),
            CompositionShingles => ("residential208-shingles", 1.28),
            PaintedClapboard => ("residential208-clapboard", 1.44),
            Glass | DisplayGlass => ("glass", 1.0),
            FacadeGlass => ("facade-glass", 1.0),
            ClinicalSheet => ("clinical-sheet", 1.0),
            ClinicalPlaster => ("clinical-plaster", 1.8),
            WashableWardPaint => ("washable-ward-paint", 1.5),
            CinemaCloth => ("cinema-cloth", 0.51),
            AuditoriumPlaster => ("auditorium-plaster", 2.18),
            WorksBlock => ("works-painted-block", 1.75),
            MillBrick => ("mill-running-bond", 1.38),
            Carpet => ("dirty_carpet", 0.6),
            BankCarpet => ("bank-tobacco-twill", 1.4),
            UpperLimewash => ("upper-limewash", 1.55),
            UpperWallpaper => ("upper-sprig-paper", 1.18),
            UpperFlowerStripe => ("upper-flower-stripe", 0.92),
            UpperBoards => ("upper-strip-oak", 2.4),
        }
    }

    fn terrain(terrain: Terrain, fitted_soils: bool) -> Option<Self> {
        match terrain {
            Terrain::Sand => Some(Gravel),
            Terrain::Rock => Some(YardGradedStone),
            Terrain::Road => Some(Asphalt),
            Terrain::Pavement => Some(Concrete),
            Terrain::Grass => Some(Grass),
            Terrain::Forest => Some(LeafLitter),
            Terrain::Field => Some(if fitted_soils { FieldLoam } else { Soil }),
            Terrain::Water => Some(Water),
            Terrain::Bridge | Terrain::Floor => None,
        }
    }

    /// Core outdoor terrain, road, urban paving, and architectural wall/roof surfaces eagerly
    /// queued at startup (~21×3 = 63 KTX2s) so zero streets, plazas, or `v400` buildings render
    /// as untextured flat plastic while async lazy loading catches up.
    pub(super) const fn is_startup_core(self) -> bool {
        matches!(
            self,
            Asphalt
                | Concrete
                | Grass
                | CutTurf
                | LeafLitter
                | Soil
                | FieldLoam
                | GroundedLoam
                | Gravel
                | ShoulderGravel
                | YardGradedStone
                | FrontageBroomConcrete
                | ParkSetts
                | CornerClaySetts
                | ResidentialLimestone
                | TowerDressedStone
                | StripBrick
                | MillBrick
                | Siding
                | Slate
                | RoofTile
        )
    }

    /// Outdoor paved ground surfaces wrapped in live [`ContinuumPatchyWetnessMaterial`]
    /// (`patchy_wetness.wesl` + `Ring1ContinuumState::cells_buffer`).
    pub(super) const OUTDOOR_PAVED_WET: [Self; 6] = [
        Asphalt,
        Concrete,
        FrontageBroomConcrete,
        ParkSetts,
        CornerClaySetts,
        Terrazzo,
    ];

    /// Exterior architectural wall surfaces wrapped in [`FacadeWeatheringMaterial`]
    /// (`facade_weathering.wesl`) for sidewalk splashback dirt skirts, rain streaks, and patina.
    pub(super) const WEATHERED_EXTERIOR_WALLS: [Self; 9] = [
        ResidentialLimestone,
        TowerDressedStone,
        StripBrick,
        MillBrick,
        Brick,
        Siding,
        PaintedClapboard,
        UpperLimewash,
        AuditoriumPlaster,
    ];

    /// Roof and snow-drift surfaces blanketed by crisp winter PBR snowpack during cold snaps.
    pub(super) const WINTER_SNOW_ROOFS: [Self; 5] =
        [RoofTile, Slate, CompositionShingles, Felt, Sheet];

    /// Unpaved ground, turf, and soil surfaces blanketed by crisp winter PBR snowpack.
    pub(super) const WINTER_SNOW_GROUND: [Self; 12] = [
        Grass,
        CutTurf,
        LeafLitter,
        Soil,
        FieldLoam,
        GroundedLoam,
        GardenMulch,
        GroundedBark,
        Gravel,
        ShoulderGravel,
        YardGradedStone,
        YardGravelShoulder,
    ];

    #[inline]
    pub(super) fn uses_extended_material(self) -> bool {
        Self::OUTDOOR_PAVED_WET.contains(&self) || Self::WEATHERED_EXTERIOR_WALLS.contains(&self)
    }

    #[inline]
    pub(super) fn receives_winter_snow(self) -> bool {
        Self::WINTER_SNOW_ROOFS.contains(&self) || Self::WINTER_SNOW_GROUND.contains(&self)
    }
}

/// Marker attached only when a chunk surface mesh had to fall back to `StandardMaterial`
/// before `live.surfaces.extended` was ready, allowing `continuum_field` to upgrade it
/// in-place with zero chunk rebuilds or allocations.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PendingExtendedSurfaceUpgrade(pub(super) Surface);

pub(super) struct ExtendedSurfaceMaterials {
    pub(super) paved_wet: [(Surface, Handle<ContinuumPatchyWetnessMaterial>); 6],
    pub(super) facade_weathered: [(Surface, Handle<FacadeWeatheringMaterial>); 9],
    /// Dedicated 2K Parisian flagstone wet-puddle material for ArchViz Civic Plaza & Cafe patios.
    pub(super) flagstone_2k_wet: Handle<ContinuumPatchyWetnessMaterial>,
    /// Dedicated 2K Parisian cobblestone wet-puddle material for ArchViz Tavern terraces.
    pub(super) cobble_2k_wet: Handle<ContinuumPatchyWetnessMaterial>,
}

impl ExtendedSurfaceMaterials {
    #[inline]
    pub(super) fn paved_wet_handle(
        &self,
        surface: Surface,
    ) -> Option<&Handle<ContinuumPatchyWetnessMaterial>> {
        self.paved_wet
            .iter()
            .find_map(|(s, h)| (*s == surface).then_some(h))
    }

    #[inline]
    pub(super) fn weathered_wall_handle(
        &self,
        surface: Surface,
    ) -> Option<&Handle<FacadeWeatheringMaterial>> {
        self.facade_weathered
            .iter()
            .find_map(|(s, h)| (*s == surface).then_some(h))
    }
}

struct SnowSurfaceTextures {
    diffuse: Handle<Image>,
    normal: Handle<Image>,
    arm: Handle<Image>,
}

pub(super) struct Materials {
    pub(super) standard: [Handle<StandardMaterial>; Surface::ALL.len()],
    pub(super) water: Handle<WaterMaterial>,
    pub(super) pool_water: Handle<WaterMaterial>,
    pub(super) facade_glass: Handle<FacadeGlassMaterial>,
    pub(super) extended: Arc<std::sync::OnceLock<ExtendedSurfaceMaterials>>,
    /// Bitmask tracking which `Surface` variants have had their KTX2 textures queued.
    ktx2_loaded_mask: Arc<AtomicU64>,
    snow_textures: Arc<std::sync::OnceLock<SnowSurfaceTextures>>,
    snow_active_materials: Arc<AtomicBool>,
    /// Active winter snowpack depth in millimetres (`0` when melted/non-winter).
    winter_snow_depth_mm: Arc<AtomicU32>,
    washable_ward_walls: bool,
}

impl Default for Materials {
    fn default() -> Self {
        Self {
            standard: std::array::from_fn(|_| Handle::default()),
            water: Handle::default(),
            pool_water: Handle::default(),
            facade_glass: Handle::default(),
            extended: Arc::new(std::sync::OnceLock::new()),
            ktx2_loaded_mask: Arc::new(AtomicU64::new(u64::MAX)),
            snow_textures: Arc::new(std::sync::OnceLock::new()),
            snow_active_materials: Arc::new(AtomicBool::new(false)),
            winter_snow_depth_mm: Arc::new(AtomicU32::new(0)),
            washable_ward_walls: false,
        }
    }
}

fn load_surface_channel(server: &AssetServer, surface: Surface, channel: &str) -> Handle<Image> {
    let (name, _) = surface.scan();
    let is_srgb = channel == "Diffuse";
    let ktx2_path = format!("kits/surfaces/{name}-{channel}.ktx2");
    let asset_path = if matches!(surface, LivingParquet | KitchenQuarry | FarmConcrete) {
        weathering::prefer_ktx2(&ktx2_path, &format!("kits/surfaces/{name}-{channel}.png"))
    } else if matches!(
        surface,
        ClinicalSheet
            | ClinicalPlaster
            | WashableWardPaint
            | CinemaCloth
            | AuditoriumPlaster
            | MillBrick
            | WorksBlock
            | BankCarpet
            | UpperLimewash
            | UpperWallpaper
            | UpperFlowerStripe
            | UpperBoards
            | ParkSetts
    ) {
        weathering::prefer_ktx2(&ktx2_path, &format!("kits/surfaces/{name}.png"))
    } else {
        ktx2_path
    };
    server
        .load_builder()
        .with_settings(move |s: &mut ImageLoaderSettings| {
            s.is_srgb = is_srgb;
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                anisotropy_clamp: 8,
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load(asset_path)
}

fn apply_surface_textures(mat: &mut StandardMaterial, server: &AssetServer, surface: Surface) {
    let (name, _) = surface.scan();
    let single_png_fallback = matches!(
        surface,
        ClinicalSheet
            | ClinicalPlaster
            | WashableWardPaint
            | CinemaCloth
            | AuditoriumPlaster
            | MillBrick
            | WorksBlock
            | BankCarpet
            | UpperLimewash
            | UpperWallpaper
            | UpperFlowerStripe
            | UpperBoards
            | ParkSetts
    ) && !weathering::asset_file_exists(
        std::path::Path::new("assets"),
        &format!("kits/surfaces/{name}-arm.ktx2"),
    );
    if single_png_fallback {
        mat.base_color_texture = Some(load_surface_channel(server, surface, "Diffuse"));
        mat.perceptual_roughness = if surface == WashableWardPaint {
            0.69
        } else {
            0.79
        };
        mat.reflectance = 0.25;
        return;
    }
    let arm = load_surface_channel(server, surface, "arm");
    let matte_plaster = matches!(surface, ClinicalPlaster | WashableWardPaint);
    mat.base_color_texture = Some(load_surface_channel(server, surface, "Diffuse"));
    mat.normal_map_texture = Some(load_surface_channel(server, surface, "nor_gl"));
    mat.metallic_roughness_texture = Some(arm.clone());
    mat.occlusion_texture = Some(arm);
    mat.metallic = if matte_plaster { 0.0 } else { 1.0 };
    if mat.base_color == Color::WHITE && mat.perceptual_roughness >= 0.89 {
        mat.perceptual_roughness = if matte_plaster { 0.90 } else { 1.0 };
    }
    mat.reflectance = if matte_plaster { 0.24 } else { 0.5 };
    if matches!(surface, ShoulderGravel | YardGravelShoulder) {
        mat.alpha_mode = AlphaMode::Mask(0.35);
    }
}

impl Materials {
    #[cfg(test)]
    pub(super) fn is_surface_loaded(&self, surface: Surface) -> bool {
        let bit = 1u64 << (surface as usize);
        (self.ktx2_loaded_mask.load(Ordering::Acquire) & bit) != 0
    }

    #[cfg(test)]
    pub(super) fn loaded_ktx2_surface_count(&self) -> usize {
        Surface::ALL
            .iter()
            .filter(|&&s| {
                !matches!(s, Glass | DisplayGlass | Water | PoolWater | FacadeGlass)
                    && (s != WashableWardPaint || self.washable_ward_walls)
                    && self.is_surface_loaded(s)
            })
            .count()
    }

    /// Synchronously attach a lazy surface's KTX2 textures into its pre-allocated material slot.
    #[cfg(test)]
    pub(super) fn ensure_surface_loaded_now(
        &self,
        surface: Surface,
        server: &AssetServer,
        materials: &mut Assets<StandardMaterial>,
    ) -> bool {
        let bit = 1u64 << (surface as usize);
        if (self.ktx2_loaded_mask.fetch_or(bit, Ordering::AcqRel) & bit) != 0 {
            return false;
        }
        if matches!(
            surface,
            Glass | DisplayGlass | Water | PoolWater | FacadeGlass
        ) || (surface == WashableWardPaint && !self.washable_ward_walls)
        {
            return false;
        }
        if let Some(mut mat) = materials.get_mut(&self.standard[surface as usize]) {
            apply_surface_textures(&mut mat, server, surface);
            return true;
        }
        false
    }

    /// Lazy-load a surface's KTX2 textures on first encounter without adding new material assets
    /// after startup (`0` steady-state `Assets<StandardMaterial>` growth).
    pub(super) fn request_surface(&self, surface: Surface, commands: &mut Commands) {
        let bit = 1u64 << (surface as usize);
        if (self.ktx2_loaded_mask.load(Ordering::Acquire) & bit) != 0 {
            return;
        }
        if (self.ktx2_loaded_mask.fetch_or(bit, Ordering::AcqRel) & bit) != 0 {
            return;
        }
        if matches!(
            surface,
            Glass | DisplayGlass | Water | PoolWater | FacadeGlass
        ) || (surface == WashableWardPaint && !self.washable_ward_walls)
        {
            return;
        }
        let handle = self.standard[surface as usize].clone();
        commands.queue(move |world: &mut World| {
            let Some(server) = world.get_resource::<AssetServer>().cloned() else {
                return;
            };
            let Some(mut materials) = world.get_resource_mut::<Assets<StandardMaterial>>() else {
                return;
            };
            if let Some(mut mat) = materials.get_mut(&handle) {
                apply_surface_textures(&mut mat, &server, surface);
            }
        });
    }

    pub(super) fn new(
        server: &AssetServer,
        materials: &mut Assets<StandardMaterial>,
        water_materials: &mut Assets<WaterMaterial>,
        glass_materials: &mut Assets<FacadeGlassMaterial>,
        kit: &Kit,
    ) -> Self {
        let water_normal = server
            .load_builder()
            .with_settings(|s: &mut ImageLoaderSettings| {
                s.is_srgb = false;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    anisotropy_clamp: 8,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load("kits/surfaces/water-nor_gl.ktx2");
        let [deep, shallow, _silt] = landscape::water_to_silt(kit);
        let water = water_materials.add(ExtendedMaterial {
            base: StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                normal_map_texture: None,
                perceptual_roughness: 0.08,
                reflectance: 0.50,
                ior: 1.333,
                ..default()
            },
            extension: WaterExt {
                water: WaterParams {
                    deep_color: Vec4::new(deep[0], deep[1], deep[2], 1.0),
                    shallow_color: Vec4::new(shallow[0], shallow[1], shallow[2], 0.28),
                    flow_params: Vec4::new(0.85, 0.52, 0.35, 0.25),
                    wave_params: Vec4::new(0.65, 0.04, 0.02, 0.35),
                },
                water_normal_map: water_normal.clone(),
            },
        });
        // Dedicated architectural fountain & reflecting pool water (`water.wesl` deep charcoal-teal
        // Beer-Lambert depth, delicate capillary ripples, and crisp grazing sky/tree Fresnel
        // reflection — strictly zero artificial neon emissive!).
        let pool_water = water_materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: Color::srgba(0.03, 0.09, 0.11, 0.86),
                emissive: LinearRgba::BLACK,
                alpha_mode: AlphaMode::Blend,
                normal_map_texture: None,
                perceptual_roughness: 0.018,
                reflectance: 0.84,
                clearcoat: 1.0,
                clearcoat_perceptual_roughness: 0.018,
                ior: 1.333,
                ..default()
            },
            extension: WaterExt {
                water: WaterParams {
                    // `deep_color.a` = Beer-Lambert absorption scale; `shallow_color.a` in
                    // `(0.005, 0.05)` activates architectural pool caustics without river foam.
                    deep_color: Vec4::new(0.007, 0.028, 0.040, 4.8),
                    shallow_color: Vec4::new(0.022, 0.072, 0.086, 0.018),
                    flow_params: Vec4::new(0.55, 0.35, 0.20, 0.92),
                    wave_params: Vec4::new(0.54, 0.042, 0.022, 0.05),
                },
                water_normal_map: water_normal,
            },
        });

        // Box-projected interior-mapping parallax glazing (`v12c`) synced to circadian light.
        let facade_glass = glass_materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: Color::WHITE,
                alpha_mode: AlphaMode::Opaque,
                opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                perceptual_roughness: 0.06,
                reflectance: 0.76,
                metallic: 0.12,
                clearcoat: 1.0,
                clearcoat_perceptual_roughness: 0.03,
                ..default()
            },
            extension: FacadeGlassExt {
                glass: FacadeGlassParams {
                    interior_params: Vec4::new(1.85, 0.34, 0.30, 0.0),
                    reflection_params: Vec4::new(0.42, 0.56, 0.76, 0.74),
                },
            },
        });

        let washable_ward_walls = kit.washable_ward_walls();
        let mut loaded_mask = 0u64;
        let standard = Surface::ALL.map(|surface| {
            let bit = 1u64 << (surface as usize);
            if surface == WashableWardPaint && !washable_ward_walls {
                loaded_mask |= bit;
                return Handle::default();
            }
            if matches!(surface, Glass | DisplayGlass) {
                loaded_mask |= bit;
                return materials.add(StandardMaterial {
                    base_color: if surface == DisplayGlass {
                        Color::srgba(0.72, 0.82, 0.85, 0.12)
                    } else {
                        Color::srgba(0.42, 0.64, 0.76, 0.34)
                    },
                    alpha_mode: AlphaMode::Blend,
                    perceptual_roughness: 0.055,
                    reflectance: 0.74,
                    clearcoat: 1.0,
                    clearcoat_perceptual_roughness: 0.04,
                    ..default()
                });
            }
            if matches!(surface, Water | PoolWater | FacadeGlass) {
                loaded_mask |= bit;
                return Handle::default();
            }
            let mut mat = StandardMaterial {
                base_color_texture: None,
                metallic: 0.0,
                perceptual_roughness: 0.90,
                reflectance: 0.32,
                alpha_mode: if matches!(surface, ShoulderGravel | YardGravelShoulder) {
                    AlphaMode::Mask(0.35)
                } else {
                    AlphaMode::Opaque
                },
                ..default()
            };
            if surface.is_startup_core() {
                apply_surface_textures(&mut mat, server, surface);
                loaded_mask |= bit;
            }
            materials.add(mat)
        });
        Self {
            standard,
            water,
            pool_water,
            facade_glass,
            extended: Arc::new(std::sync::OnceLock::new()),
            ktx2_loaded_mask: Arc::new(AtomicU64::new(loaded_mask)),
            snow_textures: Arc::new(std::sync::OnceLock::new()),
            snow_active_materials: Arc::new(AtomicBool::new(false)),
            winter_snow_depth_mm: Arc::new(AtomicU32::new(0)),
            washable_ward_walls,
        }
    }
}

fn load_named_surface_channel(server: &AssetServer, prefix: &str, channel: &str) -> Handle<Image> {
    let is_srgb = channel == "Diffuse";
    let asset_path = format!("kits/surfaces/{prefix}-{channel}.ktx2");
    server
        .load_builder()
        .with_settings(move |s: &mut ImageLoaderSettings| {
            s.is_srgb = is_srgb;
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                anisotropy_clamp: 8,
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load(asset_path)
}

fn load_depth_map_path(server: &AssetServer, path: &'static str) -> Handle<Image> {
    server
        .load_builder()
        .with_settings(|s: &mut ImageLoaderSettings| {
            s.is_srgb = false;
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                anisotropy_clamp: 8,
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load(path)
}

fn load_puddle_depth_map(server: &AssetServer, surface: Surface) -> Handle<Image> {
    let path = match surface {
        ParkSetts | CornerClaySetts => "kits/surfaces/cinema-parisian-cobblestone-depth.ktx2",
        FrontageBroomConcrete | Terrazzo => "kits/surfaces/cinema-parisian-flagstone-depth.ktx2",
        _ => "kits/surfaces/cinema-nuclear-concrete-depth.ktx2",
    };
    load_depth_map_path(server, path)
}

fn default_facade_weathering_params(surface: Surface) -> FacadeWeatheringParams {
    match surface {
        ResidentialLimestone | TowerDressedStone => FacadeWeatheringParams {
            skirt_and_streaks: Vec4::new(0.0, 1.30, 0.56, 0.52),
            patina_params: Vec4::new(0.46, 0.16, 1.85, 0.14),
            grime_tint: Vec4::new(0.44, 0.43, 0.41, 0.0),
            mineral_tint: Vec4::new(0.92, 0.87, 0.78, 0.28),
        },
        StripBrick | MillBrick | Brick => FacadeWeatheringParams {
            skirt_and_streaks: Vec4::new(0.0, 1.38, 0.62, 0.56),
            patina_params: Vec4::new(0.44, 0.17, 1.95, 0.15),
            grime_tint: Vec4::new(0.38, 0.36, 0.34, 0.0),
            mineral_tint: Vec4::new(0.94, 0.86, 0.76, 0.24),
        },
        Siding | PaintedClapboard => FacadeWeatheringParams {
            skirt_and_streaks: Vec4::new(0.0, 0.96, 0.44, 0.38),
            patina_params: Vec4::new(0.36, 0.19, 1.65, 0.11),
            grime_tint: Vec4::new(0.46, 0.44, 0.40, 0.0),
            mineral_tint: Vec4::new(0.94, 0.90, 0.82, 0.20),
        },
        _ => FacadeWeatheringParams {
            skirt_and_streaks: Vec4::new(0.0, 1.18, 0.50, 0.46),
            patina_params: Vec4::new(0.42, 0.16, 1.80, 0.13),
            grime_tint: Vec4::new(0.45, 0.44, 0.42, 0.0),
            mineral_tint: Vec4::new(0.94, 0.91, 0.84, 0.24),
        },
    }
}

fn build_extended_surface_base(
    server: &AssetServer,
    surface: Surface,
    reflectance: f32,
    opaque_render_method: bevy::material::OpaqueRendererMethod,
) -> StandardMaterial {
    let arm = load_surface_channel(server, surface, "arm");
    StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(load_surface_channel(server, surface, "Diffuse")),
        normal_map_texture: Some(load_surface_channel(server, surface, "nor_gl")),
        metallic_roughness_texture: Some(arm.clone()),
        occlusion_texture: Some(arm),
        metallic: 1.0,
        perceptual_roughness: 1.0,
        reflectance,
        opaque_render_method,
        ..default()
    }
}

/// Lazily allocate the persistent world-surface [`ContinuumPatchyWetnessMaterial`] (6 outdoor paved
/// surfaces) and [`FacadeWeatheringMaterial`] (9 exterior architectural wall surfaces) once before
/// the first chunk commits (`0` steady-state material allocations).
pub(crate) fn ensure_extended_materials(
    assets: &ViewAssets,
    server: &AssetServer,
    continuum: Option<&super::continuum_field::Ring1ContinuumState>,
    wet_mats: Option<&mut Assets<ContinuumPatchyWetnessMaterial>>,
    weath_mats: Option<&mut Assets<FacadeWeatheringMaterial>>,
) {
    let Some(live) = &assets.live else {
        return;
    };
    if live.surfaces.extended.get().is_some() {
        return;
    }
    let (Some(continuum), Some(wet_mats), Some(weath_mats)) = (continuum, wet_mats, weath_mats)
    else {
        return;
    };
    let origin = continuum.field.origin_cell_xz();
    let grid_n = continuum.field.grid_n() as i32;
    let pitch = continuum.field.cell_pitch_m();
    let cells_buf = continuum.cells_buffer.clone();
    let paved_wet = Surface::OUTDOOR_PAVED_WET.map(|surface| {
        // Route patchy-wetness paved surfaces through Auto (Deferred + SSR on Vulkan, Forward on DX12).
        let base = build_extended_surface_base(
            server,
            surface,
            0.5,
            bevy::material::OpaqueRendererMethod::Auto,
        );
        let thresh = match surface {
            Asphalt => 0.56,
            ParkSetts | CornerClaySetts => 0.57,
            _ => 0.58,
        };
        let noise_freq = match surface {
            Asphalt => 0.28,
            ParkSetts | CornerClaySetts => 0.36,
            _ => 0.32,
        };
        let handle = wet_mats.add(ExtendedMaterial {
            base,
            extension: ContinuumPatchyWetnessExt {
                wet: PatchyWetnessParams {
                    wet_params: Vec4::new(0.0, thresh, noise_freq, 0.20),
                    specular_params: Vec4::new(0.018, 0.50, 0.36, 0.018),
                    reflect_tint: Vec4::new(0.46, 0.58, 0.74, 0.46),
                },
                depth_tex: load_puddle_depth_map(server, surface),
                continuum_cells: cells_buf.clone(),
                continuum_meta: super::continuum_field::ContinuumWaterMeta {
                    origin_and_grid: IVec4::new(origin[0], origin[1], grid_n, 1),
                    scale_params: Vec4::new(pitch, 2.4, 0.85, 1.0),
                },
            },
        });
        (surface, handle)
    });
    let facade_weathered = Surface::WEATHERED_EXTERIOR_WALLS.map(|surface| {
        let base = build_extended_surface_base(
            server,
            surface,
            0.5,
            bevy::material::OpaqueRendererMethod::Forward,
        );
        let handle = weath_mats.add(ExtendedMaterial {
            base,
            extension: FacadeWeatheringExt {
                weath: default_facade_weathering_params(surface),
            },
        });
        (surface, handle)
    });
    let mut build_named_wet = |prefix: &str, depth_path: &'static str, tint: Color, freq: f32| {
        let arm = load_named_surface_channel(server, prefix, "arm");
        let base = StandardMaterial {
            base_color: tint,
            base_color_texture: Some(load_named_surface_channel(server, prefix, "Diffuse")),
            normal_map_texture: Some(load_named_surface_channel(server, prefix, "nor_gl")),
            metallic_roughness_texture: Some(arm.clone()),
            occlusion_texture: Some(arm),
            metallic: 1.0,
            perceptual_roughness: 1.0,
            reflectance: 0.5,
            opaque_render_method: bevy::material::OpaqueRendererMethod::Auto,
            ..default()
        };
        wet_mats.add(ExtendedMaterial {
            base,
            extension: ContinuumPatchyWetnessExt {
                wet: PatchyWetnessParams {
                    wet_params: Vec4::new(0.0, 0.57, freq, 0.20),
                    specular_params: Vec4::new(0.018, 0.50, 0.38, 0.018),
                    reflect_tint: Vec4::new(0.46, 0.58, 0.74, 0.48),
                },
                depth_tex: load_depth_map_path(server, depth_path),
                continuum_cells: cells_buf.clone(),
                continuum_meta: super::continuum_field::ContinuumWaterMeta {
                    origin_and_grid: IVec4::new(origin[0], origin[1], grid_n, 1),
                    scale_params: Vec4::new(pitch, 2.4, 0.85, 1.0),
                },
            },
        })
    };
    let flagstone_2k_wet = build_named_wet(
        "cinema-parisian-flagstone",
        "kits/surfaces/cinema-parisian-flagstone-depth.ktx2",
        Color::srgb(0.86, 0.82, 0.76),
        0.34,
    );
    let cobble_2k_wet = build_named_wet(
        "cinema-parisian-cobblestone",
        "kits/surfaces/cinema-parisian-cobblestone-depth.ktx2",
        Color::srgb(0.84, 0.80, 0.74),
        0.38,
    );
    let _ = live.surfaces.extended.set(ExtendedSurfaceMaterials {
        paved_wet,
        facade_weathered,
        flagstone_2k_wet,
        cobble_2k_wet,
    });
}

/// Update live rain puddles, sky Fresnel reflection tints, Ring-1 continuum cell metadata, and
/// rain-driven facade runoff streaks in-place (`0` material allocations, `0` chunk rebuilds).
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_extended_weather_materials(
    assets: &ViewAssets,
    wet_mats: Option<&mut Assets<ContinuumPatchyWetnessMaterial>>,
    weath_mats: Option<&mut Assets<FacadeWeatheringMaterial>>,
    wetness_01: f32,
    precip_01: f32,
    puddle_coverage_01: f32,
    daylight_01: f32,
    local_ground_y: f32,
    curr_origin: [i32; 2],
    grid_n: i32,
    pitch_m: f32,
) {
    let Some(live) = &assets.live else {
        return;
    };
    let Some(ext) = live.surfaces.extended.get() else {
        return;
    };
    let wet = wetness_01.clamp(0.0, 1.0);
    let cov = puddle_coverage_01.clamp(0.0, 1.0);
    let precip = precip_01.clamp(0.0, 1.0);
    let day = daylight_01.clamp(0.0, 1.0);
    // Crisp overcast steel-blue sky reflection by day blending smoothly to warm streetlamp amber at night.
    let reflect_rgb = Vec3::new(0.84, 0.56, 0.28).lerp(Vec3::new(0.46, 0.58, 0.74), day);
    let fresnel_boost = 0.30 + 0.26 * wet + 0.10 * cov;
    let ripple_amp = if precip > 0.05 {
        0.012 + 0.020 * precip
    } else {
        0.0
    };
    let next_meta = super::continuum_field::ContinuumWaterMeta {
        origin_and_grid: IVec4::new(curr_origin[0], curr_origin[1], grid_n, 1),
        scale_params: Vec4::new(pitch_m, 2.4, 0.85, 1.0),
    };

    if let Some(wet_mats) = wet_mats {
        for (surface, handle) in &ext.paved_wet {
            if let Some(mut mat) = wet_mats.get_mut(handle) {
                let base_thresh = match *surface {
                    Asphalt => 0.56,
                    ParkSetts | CornerClaySetts => 0.57,
                    _ => 0.58,
                };
                // Heavy rain/puddle coverage forms bold organic ~30-42% mirror pools framed by
                // deep porous wet stone rather than washing out the entire plaza in uniform sheen.
                let thresh = (base_thresh - 0.08 * cov).clamp(0.49, 0.62);
                let freq = mat.extension.wet.wet_params.z;
                mat.extension.wet.wet_params = Vec4::new(wet, thresh, freq, 0.20);
                mat.extension.wet.specular_params =
                    Vec4::new(0.018, 0.50, fresnel_boost, ripple_amp);
                mat.extension.wet.reflect_tint =
                    Vec4::new(reflect_rgb.x, reflect_rgb.y, reflect_rgb.z, 0.46);
                mat.extension.continuum_meta = next_meta;
            }
        }
        for (handle, base_thresh) in [
            (&ext.flagstone_2k_wet, 0.57_f32),
            (&ext.cobble_2k_wet, 0.56_f32),
        ] {
            if let Some(mut mat) = wet_mats.get_mut(handle) {
                let thresh = (base_thresh - 0.08 * cov).clamp(0.49, 0.62);
                let freq = mat.extension.wet.wet_params.z;
                mat.extension.wet.wet_params = Vec4::new(wet, thresh, freq, 0.20);
                mat.extension.wet.specular_params =
                    Vec4::new(0.018, 0.50, fresnel_boost, ripple_amp);
                mat.extension.wet.reflect_tint =
                    Vec4::new(reflect_rgb.x, reflect_rgb.y, reflect_rgb.z, 0.48);
                mat.extension.continuum_meta = next_meta;
            }
        }
    }

    if let Some(weath_mats) = weath_mats {
        for (surface, handle) in &ext.facade_weathered {
            if let Some(mut mat) = weath_mats.get_mut(handle) {
                let base_p = default_facade_weathering_params(*surface);
                mat.extension.weath.skirt_and_streaks.x = local_ground_y;
                mat.extension.weath.skirt_and_streaks.w =
                    (base_p.skirt_and_streaks.w + 0.24 * wet).min(0.92);
                mat.extension.weath.patina_params.w =
                    (base_p.patina_params.w + 0.14 * wet).min(0.36);
            }
        }
    }
}

/// Bind or restore crisp PBR winter snowpack (`alpine-neve-snow`) in-place across roof,
/// windward snow-drift (`Felt`), and unpaved ground/turf materials (`0` material allocations).
pub(crate) fn sync_winter_snow_materials(
    assets: &ViewAssets,
    server: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
    snow: worldgen::WinterSnowDriftProfile,
) {
    let Some(live) = &assets.live else {
        return;
    };
    let depth_mm = if snow.active {
        (snow.ground_snow_depth_m.clamp(0.05, 0.50) * 1000.0).round() as u32
    } else {
        0
    };
    live.surfaces
        .winter_snow_depth_mm
        .store(depth_mm, Ordering::Release);

    let was_active = live
        .surfaces
        .snow_active_materials
        .swap(snow.active, Ordering::AcqRel);
    if snow.active == was_active {
        return;
    }

    if snow.active {
        let snow_tex = live
            .surfaces
            .snow_textures
            .get_or_init(|| SnowSurfaceTextures {
                diffuse: load_named_surface_channel(server, "alpine-neve-snow", "Diffuse"),
                normal: load_named_surface_channel(server, "alpine-neve-snow", "nor_gl"),
                arm: load_named_surface_channel(server, "alpine-neve-snow", "arm"),
            });
        for surface in Surface::WINTER_SNOW_ROOFS
            .into_iter()
            .chain(Surface::WINTER_SNOW_GROUND)
        {
            let bit = 1u64 << (surface as usize);
            live.surfaces
                .ktx2_loaded_mask
                .fetch_or(bit, Ordering::AcqRel);
            if let Some(mut mat) = materials.get_mut(&live.surfaces.standard[surface as usize]) {
                mat.base_color_texture = Some(snow_tex.diffuse.clone());
                mat.normal_map_texture = Some(snow_tex.normal.clone());
                mat.metallic_roughness_texture = Some(snow_tex.arm.clone());
                mat.occlusion_texture = Some(snow_tex.arm.clone());
                mat.metallic = 0.0;
                mat.perceptual_roughness = 0.58;
                mat.reflectance = 0.44;
                mat.base_color = Color::srgb(0.95, 0.97, 0.99);
            }
        }
    } else {
        for surface in Surface::WINTER_SNOW_ROOFS
            .into_iter()
            .chain(Surface::WINTER_SNOW_GROUND)
        {
            if let Some(mut mat) = materials.get_mut(&live.surfaces.standard[surface as usize]) {
                mat.base_color = Color::WHITE;
                mat.perceptual_roughness = 1.0;
                apply_surface_textures(&mut mat, server, surface);
            }
        }
    }
}

/// Apply neutral crisp winter snowpack vertex shading (`<= 0.82` linear PBR albedo, neutral
/// CIE Lab `b*`) strictly onto upward-facing roof slopes, snow-drift prisms, and unpaved
/// ground/turf meshes when winter snowpack is active (`0` effect in non-winter seasons).
pub(super) fn apply_winter_snow_vertex_shading(
    mesh: &mut Mesh,
    surface: Surface,
    snow_depth_mm: u32,
) {
    if snow_depth_mm == 0 || !surface.receives_winter_snow() {
        return;
    }
    let snow_strength = (snow_depth_mm as f32 / 180.0).clamp(0.75, 1.0);
    let normals: Vec<[f32; 3]> = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(bevy::mesh::VertexAttributeValues::Float32x3(n)) => n.clone(),
        _ => return,
    };
    let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    else {
        return;
    };
    // Crisp neutral-cool snowpack target in linear RGB (sRGB ~[0.885, 0.896, 0.911], CIE Lab b* ~ -1.4).
    const SNOW_LIN: [f32; 3] = [0.76, 0.78, 0.81];
    for (n, c) in normals.iter().zip(colors.iter_mut()) {
        // Explicit snow-drift / snow-cap prisms emitted on `Surface::Felt` carry bright vertex tint
        // on all faces (including vertical drift sides); regular roofs/turf catch snow only on
        // upward-facing surfaces (`n.y >= 0.42`).
        let is_drift_prism = surface == Felt && c[0] >= 0.65 && c[2] >= 0.65;
        let mix_w = if is_drift_prism {
            1.0
        } else if n[1] >= 0.42 {
            ((n[1] - 0.42) / 0.32).clamp(0.0, 1.0) * snow_strength
        } else {
            0.0
        };
        if mix_w > 0.0 {
            for ch in 0..3 {
                c[ch] = c[ch] * (1.0 - mix_w) + SNOW_LIN[ch] * mix_w;
            }
        }
    }
}

pub(crate) fn apply_weather_wetness(
    view: &ViewAssets,
    materials: &mut Assets<StandardMaterial>,
    weather: sandbox_world::WeatherKind,
) {
    let Some(live) = &view.live else {
        return;
    };
    let (asphalt_r, asphalt_c, walk_r, walk_c, roof_r, roof_c, brick_r, brick_c) = match weather {
        sandbox_world::WeatherKind::Storm => (
            0.20,
            Color::srgb(0.36, 0.39, 0.45),
            0.44,
            Color::srgb(0.44, 0.47, 0.53),
            0.24,
            Color::srgb(0.48, 0.51, 0.57),
            0.46,
            Color::srgb(0.56, 0.58, 0.62),
        ),
        sandbox_world::WeatherKind::Rain => (
            0.26,
            Color::srgb(0.40, 0.43, 0.49),
            0.50,
            Color::srgb(0.48, 0.51, 0.57),
            0.34,
            Color::srgb(0.54, 0.57, 0.63),
            0.54,
            Color::srgb(0.60, 0.62, 0.66),
        ),
        sandbox_world::WeatherKind::Fog => (
            0.66,
            Color::srgb(0.89, 0.91, 0.94),
            0.78,
            Color::srgb(0.93, 0.94, 0.96),
            0.72,
            Color::srgb(0.94, 0.95, 0.97),
            0.86,
            Color::srgb(0.96, 0.96, 0.97),
        ),
        sandbox_world::WeatherKind::ColdSnap => (
            0.78,
            Color::srgb(0.92, 0.94, 0.97),
            0.76,
            Color::srgb(0.94, 0.96, 0.99),
            0.58,
            Color::srgb(0.95, 0.97, 0.99),
            0.88,
            Color::srgb(0.94, 0.95, 0.97),
        ),
        _ => (
            1.0,
            Color::WHITE,
            1.0,
            Color::WHITE,
            1.0,
            Color::WHITE,
            1.0,
            Color::WHITE,
        ),
    };
    let snow_active = live.surfaces.snow_active_materials.load(Ordering::Acquire);
    for (surface, rough, tint) in [
        (Surface::Asphalt, asphalt_r, asphalt_c),
        (Surface::Concrete, walk_r, walk_c),
        (Surface::ParkSetts, walk_r, walk_c),
        (Surface::FrontageBroomConcrete, walk_r, walk_c),
        (Surface::CornerClaySetts, walk_r, walk_c),
        (Surface::YardSweptConcrete, walk_r, walk_c),
        (Surface::RoofTile, roof_r, roof_c),
        (Surface::Slate, roof_r, roof_c),
        (Surface::CompositionShingles, roof_r, roof_c),
        (Surface::Brick, brick_r, brick_c),
    ] {
        if snow_active && surface.receives_winter_snow() {
            continue;
        }
        if let Some(mut mat) = materials.get_mut(&live.surfaces.standard[surface as usize]) {
            mat.perceptual_roughness = rough;
            mat.base_color = tint;
        }
    }
}

pub(crate) fn wind_on_water(
    time: Res<Time>,
    view: Res<ViewAssets>,
    mut water_materials: ResMut<Assets<WaterMaterial>>,
) {
    if let Some(live) = &view.live {
        let seconds = time.elapsed_secs_f64();
        if let Some(mut water) = water_materials.get_mut(&live.surfaces.water) {
            water.base.uv_transform = bevy::math::Affine2::from_translation(Vec2::new(
                (seconds * 0.025).fract() as f32,
                (seconds * 0.008).fract() as f32,
            ));
        }
        if let Some(mut pool) = water_materials.get_mut(&live.surfaces.pool_water) {
            pool.base.uv_transform = bevy::math::Affine2::from_translation(Vec2::new(
                (seconds * 0.014).fract() as f32,
                (seconds * 0.011).fract() as f32,
            ));
        }
    }
}

pub(crate) fn sync_facade_glass_lighting(
    view: Res<ViewAssets>,
    suns: Query<&DirectionalLight>,
    circadian: Option<Res<crate::lighting_cycle::CircadianLightingState>>,
    mut glass_materials: ResMut<Assets<FacadeGlassMaterial>>,
) {
    let Some(live) = &view.live else { return };
    let Some(mut mat) = glass_materials.get_mut(&live.surfaces.facade_glass) else {
        return;
    };
    let (dusk, lamps_on) = if let Some(state) = circadian.as_deref() {
        let dusk = (1.0 - state.daylight_factor).clamp(0.0, 1.0);
        (dusk, state.interior_lamps_on)
    } else {
        let sun_lux = suns.iter().next().map_or(28_000.0_f32, |l| l.illuminance);
        let dusk = 1.0 - (sun_lux / 18_000.0).clamp(0.0, 1.0).powf(0.55);
        (dusk, dusk > 0.35)
    };
    // Post-exposure HDR night glow (`emissive.a = 0.0` in `facade_glass.wesl`): stays `0.0` at
    // clear midday, warms gently at golden hour (`~2.4..3.8`), and lights ~56% of downtown rooms
    // across three Kelvin hues at blue-hour night (`~10.5`) without blowing out interior detail.
    let night_glow = if lamps_on {
        1.8 + dusk.powf(1.20) * 8.7
    } else {
        0.0
    };
    let lit_share = if lamps_on { 0.36 + dusk * 0.20 } else { 0.26 };
    mat.extension.glass.interior_params = Vec4::new(1.85, night_glow, lit_share, 0.0);
    let refl = Vec3::new(0.42, 0.56, 0.76).lerp(Vec3::new(0.06, 0.10, 0.20), dusk);
    mat.extension.glass.reflection_params = Vec4::new(refl.x, refl.y, refl.z, 0.74 - dusk * 0.32);
}

#[derive(Default)]
pub(super) struct SurfaceBatches(
    std::collections::BTreeMap<Surface, Batch>,
    Vec<(Option<Surface>, Mesh, Option<Aabb>)>,
);

impl SurfaceBatches {
    pub(super) fn with(&mut self, surface: Surface) -> &mut Batch {
        self.0.entry(surface).or_default()
    }

    pub(super) fn prebuild(&mut self, origin: Point, live: bool) {
        if self.0.is_empty() {
            return;
        }
        let batches = std::mem::take(&mut self.0);
        for (surface, batch) in batches {
            if batch.indices.is_empty() {
                continue;
            }
            if !live {
                self.1.push((None, batch.into_mesh(), None));
            } else {
                let bounds = Aabb::enclosing(batch.positions.iter().copied().map(Vec3::from_array));
                self.1
                    .push((Some(surface), material_mesh(batch, surface, origin), bounds));
            }
        }
    }

    pub(super) fn spawn_with_fallback(
        self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        parent: Entity,
        origin: Point,
    ) {
        if assets.live.is_some() {
            self.spawn(commands, meshes, assets, parent, origin, |_, _, _| {});
            return;
        }
        for (_, mesh, _) in self.1 {
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(assets.material.clone()),
                ChildOf(parent),
            ));
        }
        for batch in self
            .0
            .into_values()
            .filter(|batch| !batch.indices.is_empty())
        {
            commands.spawn((
                Mesh3d(meshes.add(batch.into_mesh())),
                MeshMaterial3d(assets.material.clone()),
                ChildOf(parent),
            ));
        }
    }

    pub(super) fn grade(&mut self, surface: &super::TerrainSurface) {
        for batch in self.0.values_mut() {
            batch.grade(surface, 0);
        }
    }

    pub(super) fn finish_soils(&mut self, plain: &mut Batch, version: u32) {
        let mut fitted = Self::default();
        for surface in [GardenMulch, CutTurf] {
            if let Some(batch) = self.0.remove(&surface) {
                fitted.0.insert(surface, batch);
            }
        }
        let fitted_ground = |surface| matches!(surface, GardenMulch | CutTurf);
        plain.extract_matching_surfaces(&mut fitted, fitted_ground);
        for batch in self.0.values_mut() {
            batch.extract_matching_surfaces(&mut fitted, fitted_ground);
        }
        self.0.extend(fitted.0);

        if version >= GROUNDED_NATURE_REGION_GENERATOR_VERSION {
            for (earlier, current) in [(FieldLoam, GroundedLoam), (GardenMulch, GroundedBark)] {
                if let Some(batch) = self.0.remove(&earlier) {
                    self.0.insert(current, batch);
                }
            }
        }
    }

    pub(super) fn ground<'a>(
        &'a mut self,
        plain: &'a mut Batch,
        terrain: Terrain,
        enabled: bool,
        fitted_soils: bool,
    ) -> &'a mut Batch {
        if enabled && let Some(surface) = Surface::terrain(terrain, fitted_soils) {
            self.0.entry(surface).or_default()
        } else {
            plain
        }
    }

    pub(super) fn into_meshes(
        self,
        origin: Point,
        live: bool,
    ) -> Vec<(Option<Surface>, Mesh, Option<Aabb>)> {
        self.0
            .into_iter()
            .filter(|(_, batch)| !batch.indices.is_empty())
            .map(|(surface, batch)| {
                if !live {
                    return (None, batch.into_mesh(), None);
                }
                let bounds = Aabb::enclosing(batch.positions.iter().copied().map(Vec3::from_array));
                (Some(surface), material_mesh(batch, surface, origin), bounds)
            })
            .collect()
    }

    pub(super) fn spawn(
        mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        parent: Entity,
        origin: Point,
        mut attach: impl FnMut(&mut Commands, Entity, Option<Aabb>),
    ) {
        if !self.1.is_empty() {
            spawn_prebuilt_meshes(
                std::mem::take(&mut self.1),
                commands,
                meshes,
                assets,
                parent,
                &mut attach,
            );
        }
        let Some(live) = &assets.live else { return };
        let snow_depth_mm = live.surfaces.winter_snow_depth_mm.load(Ordering::Acquire);
        for (surface, batch) in self.0 {
            if batch.indices.is_empty() {
                continue;
            }
            let bounds = Aabb::enclosing(batch.positions.iter().copied().map(Vec3::from_array));
            let mut built_mesh = material_mesh(batch, surface, origin);
            apply_winter_snow_vertex_shading(&mut built_mesh, surface, snow_depth_mm);
            let mesh = meshes.add(built_mesh);
            let entity = if matches!(surface, Water | PoolWater) {
                let mat = if surface == PoolWater {
                    live.surfaces.pool_water.clone()
                } else {
                    live.surfaces.water.clone()
                };
                commands
                    .spawn((Mesh3d(mesh), MeshMaterial3d(mat), ChildOf(parent)))
                    .id()
            } else if surface == FacadeGlass {
                commands
                    .spawn((
                        Mesh3d(mesh),
                        MeshMaterial3d(live.surfaces.facade_glass.clone()),
                        ChildOf(parent),
                    ))
                    .id()
            } else if let Some(wet_mat) = live
                .surfaces
                .extended
                .get()
                .and_then(|ext| ext.paved_wet_handle(surface))
            {
                commands
                    .spawn((
                        Mesh3d(mesh),
                        MeshMaterial3d(wet_mat.clone()),
                        ChildOf(parent),
                    ))
                    .id()
            } else if let Some(weath_mat) = live
                .surfaces
                .extended
                .get()
                .and_then(|ext| ext.weathered_wall_handle(surface))
            {
                commands
                    .spawn((
                        Mesh3d(mesh),
                        MeshMaterial3d(weath_mat.clone()),
                        ChildOf(parent),
                    ))
                    .id()
            } else {
                live.surfaces.request_surface(surface, commands);
                let mut ec = commands.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(live.surfaces.standard[surface as usize].clone()),
                    ChildOf(parent),
                ));
                if surface.uses_extended_material() {
                    ec.insert(PendingExtendedSurfaceUpgrade(surface));
                }
                ec.id()
            };
            attach(commands, entity, bounds);
        }
    }
}

pub(super) fn spawn_prebuilt_meshes(
    prebuilt: Vec<(Option<Surface>, Mesh, Option<Aabb>)>,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    parent: Entity,
    mut attach: impl FnMut(&mut Commands, Entity, Option<Aabb>),
) {
    let snow_depth_mm = assets.live.as_ref().map_or(0, |live| {
        live.surfaces.winter_snow_depth_mm.load(Ordering::Acquire)
    });
    for (surface, mut mesh, bounds) in prebuilt {
        if let Some(surface) = surface {
            apply_winter_snow_vertex_shading(&mut mesh, surface, snow_depth_mm);
        }
        let mesh = meshes.add(mesh);
        let entity = match (surface, &assets.live) {
            (Some(Water), Some(live)) => commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(live.surfaces.water.clone()),
                    ChildOf(parent),
                ))
                .id(),
            (Some(PoolWater), Some(live)) => commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(live.surfaces.pool_water.clone()),
                    ChildOf(parent),
                ))
                .id(),
            (Some(FacadeGlass), Some(live)) => commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(live.surfaces.facade_glass.clone()),
                    ChildOf(parent),
                ))
                .id(),
            (Some(surface), Some(live)) => {
                if let Some(wet_mat) = live
                    .surfaces
                    .extended
                    .get()
                    .and_then(|ext| ext.paved_wet_handle(surface))
                {
                    commands
                        .spawn((
                            Mesh3d(mesh),
                            MeshMaterial3d(wet_mat.clone()),
                            ChildOf(parent),
                        ))
                        .id()
                } else if let Some(weath_mat) = live
                    .surfaces
                    .extended
                    .get()
                    .and_then(|ext| ext.weathered_wall_handle(surface))
                {
                    commands
                        .spawn((
                            Mesh3d(mesh),
                            MeshMaterial3d(weath_mat.clone()),
                            ChildOf(parent),
                        ))
                        .id()
                } else {
                    live.surfaces.request_surface(surface, commands);
                    let mut ec = commands.spawn((
                        Mesh3d(mesh),
                        MeshMaterial3d(live.surfaces.standard[surface as usize].clone()),
                        ChildOf(parent),
                    ));
                    if surface.uses_extended_material() {
                        ec.insert(PendingExtendedSurfaceUpgrade(surface));
                    }
                    ec.id()
                }
            }
            _ => commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(assets.material.clone()),
                    ChildOf(parent),
                ))
                .id(),
        };
        attach(commands, entity, bounds);
    }
}

#[derive(Clone, Copy)]
pub(super) struct SurfaceProjection {
    pub origin: Vec3,
    pub u: Vec3,
    pub v: Vec3,
}

fn material_mesh(mut batch: Batch, surface: Surface, origin: Point) -> Mesh {
    let (_, scale) = surface.scan();
    let phase = |i: i32| f64::from(i).rem_euclid(scale) as f32;
    let offset = Vec3::new(phase(origin.x), 0., phase(origin.y));
    let mut uvs = Vec::with_capacity(batch.positions.len());
    let mut tangents = Vec::with_capacity(batch.positions.len());
    let mut projections = batch.surface_projections.iter().peekable();
    let mut projection = None;
    for (index, ((p, n), tint)) in batch
        .positions
        .iter()
        .zip(&batch.normals)
        .zip(&mut batch.colors)
        .enumerate()
    {
        if projections.peek().is_some_and(|entry| *entry.0 == index) {
            projection = projections.next();
        }
        let local = projection.filter(|entry| index < *entry.0 + 4);
        let p = Vec3::from_array(*p) + local.map_or(offset, |(_, basis)| -basis.origin);
        let n = Vec3::from_array(*n);
        // Slate courses and metal channels follow the eave and fall of a pitched roof.
        let roof = matches!(surface, Slate | RoofTile | Sheet | CompositionShingles) && n.y > 0.5;
        let (s, t) = if let Some((_, basis)) = local {
            (basis.u, basis.v)
        } else if roof && n.x.abs().max(n.z.abs()) > 0.001 {
            if n.x.abs() > n.z.abs() {
                (Vec3::Z, Vec3::X * n.x.signum())
            } else {
                (Vec3::X, Vec3::Z * n.z.signum())
            }
        } else if n.y.abs() >= n.x.abs().max(n.z.abs()) {
            if surface == GymMapleAcross {
                (Vec3::NEG_Z, Vec3::X)
            } else {
                (Vec3::X, Vec3::Z)
            }
        } else if n.x.abs() > n.z.abs() {
            (Vec3::Z, Vec3::NEG_Y)
        } else {
            (Vec3::X, Vec3::NEG_Y)
        };
        let v = if surface == WashableWardPaint {
            // The scuffed lower finish follows each real storey's floor line.
            -(p.y - FLOOR) / storey_elevation(BuildingKind::Hospital, 1)
        } else {
            p.dot(t) / scale as f32
        };
        uvs.push([p.dot(s) / scale as f32, v]);
        let tangent = (s - n * n.dot(s)).normalize_or_zero();
        let sign = n.cross(tangent).dot(-t).signum();
        tangents.push(tangent.extend(sign).to_array());
        if matches!(surface, Glass | DisplayGlass) {
            // The plain mesh carries an opaque distant-pane tint for historical
            // captures. Live glass derives transmission and colour from its material.
            *tint = [1.; 4];
        } else if surface != Water {
            // Linear albedo must stay physically <= 0.82 on non-emissive surfaces.
            for c in &mut tint[..3] {
                *c = c.min(0.82);
            }
            if matches!(surface, ShoulderGravel | YardGravelShoulder) {
                // Organic masked/vertex-blended roadside shoulder: subtly break up the alpha mask
                // transition with deterministic world-phase pebble grain (zero blend overdraw).
                let a = tint[3].clamp(0.0, 1.0);
                if a > 0.05 && a < 0.95 {
                    let pebble = ((p.x * 7.3 + p.z * 5.7).sin() * 0.5
                        + (p.x * 13.1 - p.z * 11.9).cos() * 0.5)
                        * 0.06;
                    tint[3] = (a + pebble).clamp(0.0, 1.0);
                    let verge_mix = (1.0 - a) * 0.16;
                    tint[0] = tint[0] * (1.0 - verge_mix) + 0.30 * verge_mix;
                    tint[1] = tint[1] * (1.0 - verge_mix) + 0.32 * verge_mix;
                    tint[2] = tint[2] * (1.0 - verge_mix) + 0.24 * verge_mix;
                }
            }
        }
    }
    let mut mesh = batch.into_mesh();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
    mesh
}

impl Batch {
    pub(super) fn cut_turf(&mut self, at: Vec3, mowing_tone: f32) {
        // Near-neutral reflectance lets the authored vegetation carry the colour.
        self.surface_top(
            at,
            Vec2::ONE,
            color([0.73, 0.74, 0.72], mowing_tone),
            CutTurf,
        );
    }

    pub(super) fn surface_face(&mut self, corners: [Vec3; 4], tint: Tint, surface: Surface) {
        self.surface_quads.push((self.indices.len(), surface));
        self.face(corners, tint);
    }

    pub(super) fn projected_surface_face(
        &mut self,
        corners: [Vec3; 4],
        tint: Tint,
        surface: Surface,
        projection: SurfaceProjection,
    ) {
        self.surface_projections
            .insert(self.positions.len(), projection);
        self.surface_face(corners, tint, surface);
    }

    pub(super) fn projected_surface_face_colors(
        &mut self,
        corners: [Vec3; 4],
        tints: [Tint; 4],
        surface: Surface,
        projection: SurfaceProjection,
    ) {
        self.surface_projections
            .insert(self.positions.len(), projection);
        self.surface_quads.push((self.indices.len(), surface));
        self.face_colors(corners, tints);
    }

    pub(super) fn surface_top(&mut self, center: Vec3, size: Vec2, tint: Tint, surface: Surface) {
        self.surface_quads.push((self.indices.len(), surface));
        self.horizontal(center, size, tint);
    }

    /// Split only named wall and roof faces; windows, trim and occluders keep their actual geometry.
    pub(super) fn extract_surfaces(&mut self) -> SurfaceBatches {
        let mut batches = SurfaceBatches::default();
        self.extract_matching_surfaces(&mut batches, |_| true);
        batches
    }

    fn extract_matching_surfaces(
        &mut self,
        batches: &mut SurfaceBatches,
        select: impl Fn(Surface) -> bool,
    ) {
        if !self
            .surface_quads
            .iter()
            .any(|&(_, surface)| select(surface))
        {
            return;
        }
        let indices = std::mem::take(&mut self.indices);
        let tagged = std::mem::take(&mut self.surface_quads);
        let mut previous = 0;
        for (start, surface) in tagged {
            self.indices.extend_from_slice(&indices[previous..start]);
            if select(surface) {
                let i = indices[start] as usize;
                let dest = batches.with(surface);
                if let Some(projection) = self.surface_projections.remove(&i) {
                    dest.surface_projections
                        .insert(dest.positions.len(), projection);
                }
                dest.face_colors(
                    std::array::from_fn(|j| Vec3::from_array(self.positions[i + j])),
                    std::array::from_fn(|j| self.colors[i + j]),
                );
            } else {
                self.surface_quads.push((self.indices.len(), surface));
                self.indices.extend_from_slice(&indices[start..start + 6]);
            }
            previous = start + 6;
        }
        self.indices.extend_from_slice(&indices[previous..]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timber_coordinates_follow_a_joinery_face_through_extraction_and_rotation() {
        use bevy::mesh::VertexAttributeValues;

        let bake = |origin, rotation: Quat| {
            let mut geometry = Batch::default();
            geometry.face([Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Y], [1.; 4]);
            geometry.projected_surface_face(
                [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y]
                    .map(|point| origin + rotation * point),
                [1.; 4],
                DoorTimber,
                SurfaceProjection {
                    origin,
                    u: rotation * Vec3::Y,
                    v: rotation * Vec3::X,
                },
            );
            material_mesh(
                geometry.extract_surfaces().0.remove(&DoorTimber).unwrap(),
                DoorTimber,
                Point::new(-999, 732),
            )
        };
        for (origin, rotation) in [
            (Vec3::ZERO, Quat::IDENTITY),
            (Vec3::new(4., 3., -9.), Quat::from_rotation_y(FRAC_PI_2)),
        ] {
            let mesh = bake(origin, rotation);
            let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("the wood face has no texture coordinates");
            };
            for (actual, expected) in uvs.iter().zip([[0., 0.], [0., 1.], [1., 1.], [1., 0.]]) {
                assert!(Vec2::from_array(*actual).abs_diff_eq(Vec2::from_array(expected), 0.00001));
            }
        }
    }

    #[test]
    fn cut_turf_leaves_its_inherited_ground_batch() {
        let mut plain = Batch::default();
        let mut surfaces = SurfaceBatches::default();
        let field = surfaces.with(Grass);
        field.horizontal(Vec3::ZERO, Vec2::ONE, [1.; 4]);
        field.cut_turf(Vec3::X, 1.0);
        surfaces.finish_soils(
            &mut plain,
            worldgen::regional::LANDSCAPE_TURF_REGION_GENERATOR_VERSION,
        );
        assert_eq!(surfaces.0[&Grass].indices.len(), 6);
        assert_eq!(surfaces.0[&CutTurf].indices.len(), 6);
        assert!(surfaces.0[&CutTurf].positions.iter().all(|p| p[0] >= 0.5));
    }

    #[test]
    fn ground_and_raised_beds_keep_their_versioned_finish() {
        let grounded = GROUNDED_NATURE_REGION_GENERATOR_VERSION;
        for (version, loam, bark) in [
            (grounded - 1, FieldLoam, GardenMulch),
            (grounded, GroundedLoam, GroundedBark),
        ] {
            let mut plain = Batch::default();
            let mut surfaces = SurfaceBatches::default();
            plain.surface_top(Vec3::ZERO, Vec2::ONE, [1.; 4], GardenMulch);
            plain.surface_top(Vec3::X, Vec2::ONE, [1.; 4], Concrete);
            surfaces
                .with(Grass)
                .surface_top(Vec3::Z, Vec2::ONE, [1.; 4], GardenMulch);
            surfaces
                .with(GardenMulch)
                .horizontal(Vec3::Y, Vec2::ONE, [1.; 4]);
            surfaces
                .with(FieldLoam)
                .horizontal(Vec3::ZERO, Vec2::ONE, [1.; 4]);
            surfaces.finish_soils(&mut plain, version);
            assert_eq!(plain.indices.len(), 6);
            assert!(surfaces.0[&Grass].indices.is_empty());
            assert_eq!(surfaces.0[&bark].indices.len(), 18);
            assert_eq!(surfaces.0[&loam].indices.len(), 6);
            assert_eq!(surfaces.0.len(), 3);
            assert_eq!(plain.extract_surfaces().0[&Concrete].indices.len(), 6);
        }
    }

    #[test]
    fn washable_ward_paint_starts_at_the_floor_on_each_storey() {
        for level in [-1, 0, 1, 3] {
            let base = Vec3::new(
                0.,
                FLOOR + storey_elevation(BuildingKind::Hospital, level),
                0.,
            );
            let mut batch = Batch::default();
            batch.face(
                [
                    base,
                    base + Vec3::X,
                    base + Vec3::X + Vec3::Y * 0.74,
                    base + Vec3::Y * 0.74,
                ],
                [1.; 4],
            );
            let mesh = material_mesh(batch, WashableWardPaint, Point::new(-30, 41));
            let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
                mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("missing paint coordinates")
            };
            assert!((uv[0][1] + f32::from(level)).abs() < 1e-5);
            assert!((uv[2][1] - uv[0][1] + 0.74 / 3.20).abs() < 1e-5);
            assert!((uv[1][0] - uv[0][0] - 1. / 1.5).abs() < 1e-5);
        }
    }

    #[test]
    fn signed_chunk_boundary_has_the_same_repeated_physical_sample() {
        let edge = |origin: i32, local: f32| {
            let mut batch = Batch::default();
            batch.horizontal(Vec3::new(local, 0.0, 0.0), Vec2::ONE, [1.; 4]);
            let mesh = material_mesh(batch, Grass, Point::new(origin, 0));
            let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
                mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("missing coordinates")
            };
            [uv[0][0], uv[3][0]]
        };
        for origin in [-171200, -16, 0, 82720] {
            let left = edge(origin, CHUNK_SIZE as f32 - 1.);
            let right = edge(origin + CHUNK_SIZE, 0.);
            let delta = right[0] - left[1];
            assert!((delta - delta.round()).abs() < 1e-5);
        }
    }

    #[test]
    fn wall_and_roof_tangents_align_opengl_normal_upward_slopes_with_sun() {
        let mut batch = Batch::default();
        // South-facing vertical brick wall (+Z normal)
        batch.face(
            [
                Vec3::new(0., 0., 0.),
                Vec3::new(1., 0., 0.),
                Vec3::new(1., 1., 0.),
                Vec3::new(0., 1., 0.),
            ],
            [1.; 4],
        );
        let wall = material_mesh(batch, Brick, Point::new(0, 0));
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(tangents)) =
            wall.attribute(Mesh::ATTRIBUTE_TANGENT)
        else {
            panic!("missing wall tangents");
        };
        let mut mikkt = wall.clone();
        mikkt.generate_tangents().unwrap();
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(mikkt_tangents)) =
            mikkt.attribute(Mesh::ATTRIBUTE_TANGENT)
        else {
            panic!("missing generated tangents");
        };
        for (actual, expected) in tangents.iter().zip(mikkt_tangents) {
            assert!(
                Vec4::from_array(*actual).abs_diff_eq(Vec4::from_array(*expected), 1e-5),
                "tangent {actual:?} != MikkTSpace {expected:?}"
            );
            // OpenGL +G = up (Nt.y > 0) must tilt world normal upward (+Y) via B = w * cross(N, T).
            let t = Vec3::from_slice(&actual[..3]);
            let b = actual[3] * Vec3::Z.cross(t);
            assert!(b.abs_diff_eq(Vec3::Y, 1e-5));
        }

        // South-facing pitched roof slope (+Y/+Z normal)
        let mut roof_batch = Batch::default();
        roof_batch.face(
            [
                Vec3::new(0., 1., 0.),
                Vec3::new(0., 0., 1.),
                Vec3::new(1., 0., 1.),
                Vec3::new(1., 1., 0.),
            ],
            [1.; 4],
        );
        let roof = material_mesh(roof_batch, RoofTile, Point::new(0, 0));
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(roof_tangents)) =
            roof.attribute(Mesh::ATTRIBUTE_TANGENT)
        else {
            panic!("missing roof tangents");
        };
        let mut roof_mikkt = roof.clone();
        roof_mikkt.generate_tangents().unwrap();
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(roof_mikkt_tangents)) =
            roof_mikkt.attribute(Mesh::ATTRIBUTE_TANGENT)
        else {
            panic!("missing generated roof tangents");
        };
        for (actual, expected) in roof_tangents.iter().zip(roof_mikkt_tangents) {
            assert!(Vec4::from_array(*actual).abs_diff_eq(Vec4::from_array(*expected), 1e-5));
            let n = Vec3::new(0., 1., 1.).normalize();
            let t = Vec3::from_slice(&actual[..3]);
            let b = actual[3] * n.cross(t);
            assert!(b.y > 0.5, "roof bitangent must point up-slope, got {b:?}");
        }
    }

    #[test]
    fn road_gravel_shoulders_avoid_blend_overdraw_and_use_masked_vertex_blending() {
        // Verify material_mesh preserves opaque/masked gravel shoulder alpha without NaN or >0.82 albedo.
        for surface in [ShoulderGravel, YardGravelShoulder] {
            let mut batch = Batch::default();
            batch.face_colors(
                [
                    Vec3::new(0.0, 0.0, 0.0),
                    Vec3::new(1.0, 0.0, 0.0),
                    Vec3::new(1.0, 0.0, 1.0),
                    Vec3::new(0.0, 0.0, 1.0),
                ],
                [
                    [0.45, 0.42, 0.38, 1.0],
                    [0.45, 0.42, 0.38, 0.5],
                    [0.45, 0.42, 0.38, 0.0],
                    [0.45, 0.42, 0.38, 0.5],
                ],
            );
            let mesh = material_mesh(batch, surface, Point::new(0, 0));
            let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("missing shoulder vertex colors");
            };
            assert_eq!(colors[0][3], 1.0);
            assert_eq!(colors[2][3], 0.0);
            assert!(colors.iter().all(|c| c[0] <= 0.82 && c[3].is_finite()));
        }
    }

    #[test]
    fn lazy_surface_ktx2_loading_queues_only_core_terrain_defaults_at_startup() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.init_asset::<Image>();
        app.init_asset::<StandardMaterial>();
        app.init_asset::<WaterMaterial>();
        app.init_asset::<FacadeGlassMaterial>();

        let server = app.world().resource::<AssetServer>().clone();
        let kit = Kit::default();
        let mats = {
            let world = app.world_mut();
            let mut std_mats = world.remove_resource::<Assets<StandardMaterial>>().unwrap();
            let mut water_mats = world.remove_resource::<Assets<WaterMaterial>>().unwrap();
            let mut glass_mats = world
                .remove_resource::<Assets<FacadeGlassMaterial>>()
                .unwrap();
            let built = Materials::new(
                &server,
                &mut std_mats,
                &mut water_mats,
                &mut glass_mats,
                &kit,
            );
            world.insert_resource(std_mats);
            world.insert_resource(water_mats);
            world.insert_resource(glass_mats);
            built
        };

        // The 21 core terrain, road, urban paving, and architectural wall/roof surfaces are loaded
        // eagerly at startup so streets & `v400` buildings never flash untextured flat plastic;
        // specialty and interior KTX2s remain lazy-loaded.
        assert_eq!(mats.loaded_ktx2_surface_count(), 21);
        for core in [
            Asphalt,
            Concrete,
            Grass,
            FrontageBroomConcrete,
            ParkSetts,
            CornerClaySetts,
            ResidentialLimestone,
            TowerDressedStone,
            StripBrick,
            MillBrick,
            Siding,
            Slate,
            RoofTile,
        ] {
            assert!(
                mats.is_surface_loaded(core),
                "{core:?} must be loaded in startup core"
            );
        }
        assert!(!mats.is_surface_loaded(Brick));
        assert!(!mats.is_surface_loaded(LivingParquet));
        assert!(!mats.is_surface_loaded(CinemaCloth));

        let mat_count_before = app.world().resource::<Assets<StandardMaterial>>().len();
        {
            let mut std_mats = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
            assert!(
                std_mats
                    .get(&mats.standard[Brick as usize])
                    .unwrap()
                    .base_color_texture
                    .is_none()
            );
            assert!(mats.ensure_surface_loaded_now(Brick, &server, &mut std_mats));
            assert!(!mats.ensure_surface_loaded_now(Brick, &server, &mut std_mats));
            let brick = std_mats.get(&mats.standard[Brick as usize]).unwrap();
            assert!(brick.base_color_texture.is_some());
            assert!(brick.normal_map_texture.is_some());
            assert!(brick.metallic_roughness_texture.is_some());
        }
        assert!(mats.is_surface_loaded(Brick));
        assert_eq!(mats.loaded_ktx2_surface_count(), 22);
        // Lazy KTX2 population updates pre-allocated handles in-place (0 steady-state material allocs).
        assert_eq!(
            app.world().resource::<Assets<StandardMaterial>>().len(),
            mat_count_before
        );
    }

    #[test]
    fn winter_snow_vertex_shading_and_pool_water_are_physically_calibrated() {
        // 1. Upward roof/turf faces brighten cleanly to neutral snowpack while vertical soffits stay dark.
        let mut batch = Batch::default();
        // Upward pitched roof slope
        batch.face(
            [
                Vec3::new(0., 1., 0.),
                Vec3::new(0., 0., 1.),
                Vec3::new(1., 0., 1.),
                Vec3::new(1., 1., 0.),
            ],
            color([0.33, 0.27, 0.24], 1.0),
        );
        // Vertical wall/fascia face (+Z normal, n.y == 0)
        batch.face(
            [
                Vec3::new(0., 0., 1.),
                Vec3::new(1., 0., 1.),
                Vec3::new(1., 1., 1.),
                Vec3::new(0., 1., 1.),
            ],
            color([0.33, 0.27, 0.24], 1.0),
        );
        let mut mesh = material_mesh(batch, RoofTile, Point::new(0, 0));
        let before = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(bevy::mesh::VertexAttributeValues::Float32x4(c)) => c.clone(),
            _ => panic!("missing vertex colors"),
        };

        // Zero snow depth (non-winter) must leave vertex colors byte-identical.
        apply_winter_snow_vertex_shading(&mut mesh, RoofTile, 0);
        let non_winter = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(bevy::mesh::VertexAttributeValues::Float32x4(c)) => c.clone(),
            _ => panic!("missing vertex colors"),
        };
        assert_eq!(before, non_winter);

        // Active winter snowpack (220 mm) lifts upward roof slope to neutral snow <= 0.82 while
        // leaving vertical fascia vertices untouched.
        apply_winter_snow_vertex_shading(&mut mesh, RoofTile, 220);
        let winter = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(bevy::mesh::VertexAttributeValues::Float32x4(c)) => c.clone(),
            _ => panic!("missing vertex colors"),
        };
        for c in &winter[0..4] {
            assert!(
                c[0] > 0.60 && c[1] > 0.62 && c[2] > 0.65 && c[2] <= 0.82,
                "upward winter roof slope must be neutral bright snow <= 0.82, got {c:?}"
            );
        }
        assert_eq!(
            winter[4..8],
            before[4..8],
            "vertical fascia faces must not turn white under winter snow"
        );

        // 2. Architectural PoolWater preset has zero artificial neon emissive and crisp mirror specular.
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.init_asset::<Image>();
        app.init_asset::<StandardMaterial>();
        app.init_asset::<WaterMaterial>();
        app.init_asset::<FacadeGlassMaterial>();
        let server = app.world().resource::<AssetServer>().clone();
        let kit = Kit::default();
        let mats = {
            let world = app.world_mut();
            let mut std_mats = world.remove_resource::<Assets<StandardMaterial>>().unwrap();
            let mut water_mats = world.remove_resource::<Assets<WaterMaterial>>().unwrap();
            let mut glass_mats = world
                .remove_resource::<Assets<FacadeGlassMaterial>>()
                .unwrap();
            let built = Materials::new(
                &server,
                &mut std_mats,
                &mut water_mats,
                &mut glass_mats,
                &kit,
            );
            world.insert_resource(std_mats);
            world.insert_resource(water_mats);
            world.insert_resource(glass_mats);
            built
        };
        let pool = app
            .world()
            .resource::<Assets<WaterMaterial>>()
            .get(&mats.pool_water)
            .expect("pool_water material");
        assert_eq!(pool.base.emissive, LinearRgba::BLACK);
        assert!(pool.base.perceptual_roughness <= 0.05);
        assert!(pool.extension.water.wave_params.x >= 0.50);
    }
}
