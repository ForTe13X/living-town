//! Material weights for unreserved regional ground at shared metre vertices.

use super::continuum_field::{ContinuumWaterMeta, Ring1ContinuumState};
use super::*;
use crate::Expedition;
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    render::{
        render_resource::{AsBindGroup, ShaderType},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
use worldgen::{
    ecology::WoodlandShelter,
    region::ClimateSample,
    regional::{LANDSCAPE_TURF_REGION_GENERATOR_VERSION, WOODLAND_FLOOR_REGION_GENERATOR_VERSION},
};

const HALO_SIDE: usize = CHUNK_SIZE as usize + 2;
const REPEAT_METRES: f32 = 5.0;
const UV_PHASE_METRES: i32 = 40;

fn terrain_tangent([nx, ny, _]: [f32; 3]) -> [f32; 4] {
    let along = Vec2::new(ny, -nx);
    if along.length_squared() > 1e-6 {
        let a = along.normalize();
        [a.x, a.y, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0, 1.0]
    }
}

#[derive(ShaderType, Clone, Debug)]
struct ShorePalette {
    deep: Vec4,
    shallow: Vec4,
    silt: Vec4,
    grass: Vec4,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct SoilAppearance {
    fitted_turf: bool,
    woodland_floor: bool,
}

impl SoilAppearance {
    fn for_version(version: u32) -> Self {
        Self {
            fitted_turf: uses_fitted_turf(version),
            woodland_floor: version >= WOODLAND_FLOOR_REGION_GENERATOR_VERSION,
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct NaturalSoil {
    #[texture(0)]
    #[sampler(10)]
    dry_color: Handle<Image>,
    #[texture(1)]
    dry_normal: Handle<Image>,
    #[texture(2)]
    dry_arm: Handle<Image>,
    #[texture(3)]
    litter_color: Handle<Image>,
    #[texture(4)]
    litter_normal: Handle<Image>,
    #[texture(5)]
    litter_arm: Handle<Image>,
    #[texture(6)]
    silt_color: Handle<Image>,
    #[texture(7)]
    silt_normal: Handle<Image>,
    #[texture(8)]
    silt_arm: Handle<Image>,
    #[texture(9)]
    grass_color: Handle<Image>,
    #[texture(11)]
    grass_normal: Handle<Image>,
    #[texture(12)]
    grass_arm: Handle<Image>,
    #[uniform(13)]
    shore_palette: ShorePalette,
    #[uniform(14)]
    soil_params: Vec4,
    #[storage(15, read_only)]
    continuum_cells: Handle<ShaderBuffer>,
    #[uniform(16)]
    continuum_meta: ContinuumWaterMeta,
    #[uniform(17)]
    weather_season: Vec4,
    #[uniform(18)]
    seasonal_turf_tint: Vec4,
    #[uniform(19)]
    meadow_frame: Vec4,
    appearance: SoilAppearance,
}

/// Shared seasonal turf chroma uniform synced 1:1 with `outdoors.rs` grass & botanical cards
/// (warm dormant olive/sage-ochre in Winter, golden-olive in Autumn, lush green in Spring/Summer).
pub(crate) fn seasonal_soil_turf_tint(season: sandbox_world::Season) -> Vec4 {
    match season {
        sandbox_world::Season::Spring => Vec4::new(0.95, 1.05, 0.88, 0.04),
        sandbox_world::Season::Summer => Vec4::new(1.00, 1.00, 1.00, 0.00),
        sandbox_world::Season::Autumn => Vec4::new(1.16, 0.90, 0.72, 0.24),
        sandbox_world::Season::Winter => Vec4::new(1.06, 0.88, 0.76, 0.38),
    }
}

/// Wrapped continuous grass-wind clock period in seconds (`[0.0, 3600.0)`), matching `G4`'s
/// bounded-time invariant and phase-locked to `outdoors.rs` (`grass_wind.wesl`).
pub(crate) const SOIL_GRASS_WIND_TIME_WRAP_SECS: f32 = 3600.0;

/// Use a common whole-cycle period for the foreground and the soil. Reduce the
/// integer tick first so long-running saves keep the fractional simulation step.
pub(crate) fn compute_soil_wind_time_secs(world: &Sandbox) -> f32 {
    let whole = world.inhabitant_tick() % SOIL_GRASS_WIND_TIME_WRAP_SECS as u64;
    (whole as f32 + world.tick_fraction().clamp(0., 1.)) % SOIL_GRASS_WIND_TIME_WRAP_SECS
}

/// Live `(rain_wetness_01, wrapped_wind_time_s, snow_cover_01, puddle_coverage_01)` uniform vector
/// for `natural_soil.wesl` driven directly from `Sandbox::weather` + `evaluate_active_wet_puddles`
/// + wrapped simulation wind clock (`0` chunk rebuilds during rain/drying/season/wind updates).
pub(crate) fn compute_soil_weather_season_vec(world: &Sandbox) -> Vec4 {
    let weather = world.weather();
    let puddle_profile = super::non_grid::evaluate_active_wet_puddles(world);
    let base_precip = (f32::from(weather.precipitation) * 0.001).clamp(0.0, 1.0);
    let rain_wet = match weather.precipitation_state {
        sandbox_world::PrecipitationState::HeavyStorm => base_precip.max(0.95),
        sandbox_world::PrecipitationState::Rain => base_precip.max(0.78),
        sandbox_world::PrecipitationState::LightRain => base_precip.max(0.45),
        sandbox_world::PrecipitationState::Snow => 0.12,
        sandbox_world::PrecipitationState::None => match weather.kind {
            sandbox_world::WeatherKind::Storm => 0.92,
            sandbox_world::WeatherKind::Rain => 0.76,
            sandbox_world::WeatherKind::Fog => 0.28,
            _ => (puddle_profile.coverage_01 * 0.85).clamp(0.0, 1.0),
        },
    };
    let wrapped_wind_time_s = compute_soil_wind_time_secs(world);
    let snow_cover = if weather.precipitation_state == sandbox_world::PrecipitationState::Snow {
        0.72
    } else if weather.kind == sandbox_world::WeatherKind::ColdSnap
        || (world.season() == sandbox_world::Season::Winter && weather.ambient_temp_c() <= 0.5)
    {
        0.34
    } else {
        0.0
    };
    Vec4::new(
        rain_wet.clamp(0.0, 1.0),
        wrapped_wind_time_s,
        snow_cover,
        puddle_profile.coverage_01.clamp(0.0, 1.0),
    )
}

impl Material for NaturalSoil {
    fn fragment_shader() -> ShaderRef {
        "shaders/natural_soil.wesl".into()
    }
}

impl NaturalSoil {
    fn load(
        server: &AssetServer,
        kit: &Kit,
        appearance: SoilAppearance,
        continuum_cells: Handle<ShaderBuffer>,
    ) -> Self {
        let load = |name: &str, channel: &str| {
            let is_srgb = channel == "Diffuse";
            server
                .load_builder()
                .with_settings(move |settings: &mut ImageLoaderSettings| {
                    settings.is_srgb = is_srgb;
                    settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                        address_mode_u: ImageAddressMode::Repeat,
                        address_mode_v: ImageAddressMode::Repeat,
                        anisotropy_clamp: 8,
                        ..ImageSamplerDescriptor::linear()
                    });
                })
                .load(format!("kits/surfaces/{name}-{channel}.ktx2"))
        };
        let [dry_color, dry_normal, dry_arm] =
            ["Diffuse", "nor_gl", "arm"].map(|channel| load("natural-dry-loam", channel));
        let forest_floor = if appearance.woodland_floor {
            "woodland211-floor"
        } else {
            "natural-forest-litter"
        };
        let [litter_color, litter_normal, litter_arm] =
            ["Diffuse", "nor_gl", "arm"].map(|channel| load(forest_floor, channel));
        let [silt_color, silt_normal, silt_arm] =
            ["Diffuse", "nor_gl", "arm"].map(|channel| load("natural-alluvial-silt", channel));
        let [deep, shallow, silt] = landscape::water_to_silt(kit).map(Vec4::from_array);
        let grass = if appearance.fitted_turf {
            "regional-pasture"
        } else {
            "grass_ground"
        };
        Self {
            dry_color,
            dry_normal,
            dry_arm,
            litter_color,
            litter_normal,
            litter_arm,
            silt_color,
            silt_normal,
            silt_arm,
            grass_color: load(grass, "Diffuse"),
            grass_normal: load(grass, "nor_gl"),
            grass_arm: load(grass, "arm"),
            shore_palette: ShorePalette {
                deep,
                shallow,
                silt,
                // RGB compensates the legacy scan. The last component is the
                // repeat relative to the shared five-metre phase.
                grass: if appearance.fitted_turf {
                    Vec4::ONE
                } else {
                    Vec4::new(0.70, 0.86, 0.53, 2.0)
                },
            },
            soil_params: Vec4::new(1.0, 4.0, 0.035, 0.35),
            continuum_cells,
            continuum_meta: ContinuumWaterMeta {
                origin_and_grid: IVec4::ZERO,
                scale_params: Vec4::new(0.5, 2.4, 1.8, 1.0),
            },
            weather_season: Vec4::ZERO,
            seasonal_turf_tint: Vec4::new(1.0, 1.0, 1.0, 0.0),
            meadow_frame: Vec4::ZERO,
            appearance,
        }
    }
}

pub(super) fn enabled(world: &Sandbox) -> bool {
    world.generation_version() >= worldgen::regional::CLIMATE_SURFACES_REGION_GENERATOR_VERSION
}

pub(super) fn uses_fitted_turf(version: u32) -> bool {
    version >= LANDSCAPE_TURF_REGION_GENERATOR_VERSION
}

/// F9 can replace the generator version after PostStartup. Allocate the material
/// before the restored world streams its first chunk and share it across visits.
/// Also updates live rain wetness, seasonal turf chroma, and Ring-1 continuum metadata in-place
/// (`0` chunk rebuilds during rain/drying/season changes).
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare(
    expedition: Res<Expedition>,
    mut assets: ResMut<ViewAssets>,
    server: Res<AssetServer>,
    mut materials: ResMut<Assets<NaturalSoil>>,
    quality: Option<Res<super::quality::QualityTier>>,
    continuum: Option<Res<Ring1ContinuumState>>,
    mut shader_buffers: Option<ResMut<Assets<ShaderBuffer>>>,
    mut wet_puddle_mats: Option<ResMut<Assets<super::surfaces::ContinuumPatchyWetnessMaterial>>>,
    mut weath_mats: Option<ResMut<Assets<super::surfaces::FacadeWeatheringMaterial>>>,
) {
    super::surfaces::ensure_extended_materials(
        &assets,
        &server,
        continuum.as_deref(),
        wet_puddle_mats.as_deref_mut(),
        weath_mats.as_deref_mut(),
    );
    let world = &expedition.world;
    let appearance = SoilAppearance::for_version(world.generation_version());
    let pom_steps = quality.map_or(4.0, |q| q.pom_steps());
    let desired_params = Vec4::new(expedition.zoom, pom_steps, 0.035, 0.35);
    let desired_weather = compute_soil_weather_season_vec(world);
    let desired_turf_tint = seasonal_soil_turf_tint(world.season());
    let meadow_frame = sward::frame(world.seed(), expedition.render_origin, desired_weather.y);
    let desired_meta = if let Some(state) = continuum.as_deref() {
        let orig = state.field.origin_cell_xz();
        let grid_n = state.field.grid_n() as i32;
        let pitch = state.field.cell_pitch_m();
        ContinuumWaterMeta {
            origin_and_grid: IVec4::new(orig[0], orig[1], grid_n, 1),
            scale_params: Vec4::new(pitch, 2.4, 1.8, 1.0),
        }
    } else {
        ContinuumWaterMeta {
            origin_and_grid: IVec4::ZERO,
            scale_params: Vec4::new(0.5, 2.4, 1.8, 1.0),
        }
    };
    if enabled(world)
        && assets.live.as_ref().is_some_and(|live| {
            live.substrate
                .as_ref()
                .and_then(|handle| materials.get(handle))
                .is_none_or(|soil| soil.appearance != appearance)
        })
    {
        let cells_handle = if let Some(state) = continuum.as_deref() {
            state.cells_buffer.clone()
        } else if let Some(bufs) = shader_buffers.as_deref_mut() {
            let mut empty = ShaderBuffer::new(vec![0u8; 16], RenderAssetUsages::RENDER_WORLD);
            empty.label = "natural_soil_continuum_fallback".into();
            bufs.add(empty)
        } else {
            Handle::default()
        };
        let mut soil = NaturalSoil::load(&server, &assets.kit, appearance, cells_handle);
        soil.soil_params = desired_params;
        soil.weather_season = desired_weather;
        soil.seasonal_turf_tint = desired_turf_tint;
        soil.meadow_frame = meadow_frame;
        soil.continuum_meta = desired_meta;
        let material = materials.add(soil);
        if let Some(live) = &mut assets.live {
            live.substrate = Some(material);
        }
    } else if let Some(handle) = assets
        .live
        .as_ref()
        .and_then(|live| live.substrate.as_ref())
        && let Some(existing) = materials.get(handle)
    {
        let cells_changed = continuum
            .as_deref()
            .is_some_and(|state| existing.continuum_cells != state.cells_buffer);
        let needs_update = existing.soil_params != desired_params
            || existing.weather_season != desired_weather
            || existing.seasonal_turf_tint != desired_turf_tint
            || existing.meadow_frame != meadow_frame
            || existing.continuum_meta != desired_meta
            || cells_changed;
        if needs_update && let Some(mut soil) = materials.get_mut(handle) {
            soil.soil_params = desired_params;
            soil.weather_season = desired_weather;
            soil.seasonal_turf_tint = desired_turf_tint;
            soil.meadow_frame = meadow_frame;
            soil.continuum_meta = desired_meta;
            if let Some(state) = continuum.as_deref()
                && soil.continuum_cells != state.cells_buffer
            {
                soil.continuum_cells = state.cells_buffer.clone();
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Corner {
    pub weights: Tint,
    pub roadside: f32,
}

#[derive(Default)]
pub(super) struct Geometry {
    batch: Batch,
    shore: Vec<[f32; 2]>,
    prebuilt: Option<Mesh>,
}

impl Geometry {
    pub(super) fn draw(
        &mut self,
        center: Vec3,
        corners: [Corner; 4],
        depths: [f32; 9],
        curved: bool,
    ) {
        let [nw, ne, sw, se] = corners.map(|c| c.weights);
        let [edge_nw, edge_ne, edge_sw, edge_se] = corners.map(|c| c.roadside);
        // Finish the same half-metre shoreline patches as the water on the
        // other side. Interpolate weights at the new points and carry the
        // shoreline's original signed values through to the fragment shader.
        if curved || depths.iter().any(|&depth| depth < 2.0) {
            let mean = |a: Tint, b: Tint| std::array::from_fn(|i| (a[i] + b[i]) * 0.5);
            let north = mean(nw, ne);
            let south = mean(sw, se);
            self.batch.ground_patch(
                center,
                [
                    nw,
                    north,
                    ne,
                    mean(nw, sw),
                    mean(north, south),
                    mean(ne, se),
                    sw,
                    south,
                    se,
                ],
            );
            let short = [
                edge_nw,
                (edge_nw + edge_ne) * 0.5,
                edge_ne,
                (edge_nw + edge_sw) * 0.5,
                ((edge_nw + edge_ne) + (edge_sw + edge_se)) * 0.25,
                (edge_ne + edge_se) * 0.5,
                edge_sw,
                (edge_sw + edge_se) * 0.5,
                edge_se,
            ];
            self.shore
                .extend(std::array::from_fn::<_, 9, _>(|i| [depths[i], short[i]]));
        } else {
            self.batch.face_colors(
                [(-0.5, -0.5), (-0.5, 0.5), (0.5, 0.5), (0.5, -0.5)]
                    .map(|(x, z)| center + Vec3::new(x, 0.0, z)),
                [nw, sw, se, ne],
            );
            self.shore.extend([
                [depths[0], edge_nw],
                [depths[6], edge_sw],
                [depths[8], edge_se],
                [depths[2], edge_ne],
            ]);
        }
    }

    pub(super) fn grade(&mut self, surface: &super::TerrainSurface) {
        self.batch.grade(surface, 0);
    }

    pub(super) fn prebuild(&mut self, origin: Point) {
        if self.prebuilt.is_some() || self.batch.indices.is_empty() {
            return;
        }
        let batch = std::mem::take(&mut self.batch);
        let shore = std::mem::take(&mut self.shore);
        let phase_x = origin.x.rem_euclid(UV_PHASE_METRES) as f32;
        let phase_z = origin.y.rem_euclid(UV_PHASE_METRES) as f32;
        let uv: Vec<_> = batch
            .positions
            .iter()
            .map(|[x, _, z]| [(x + phase_x) / REPEAT_METRES, (z + phase_z) / REPEAT_METRES])
            .collect();
        let tangent: Vec<_> = batch.normals.iter().copied().map(terrain_tangent).collect();
        let mesh = batch
            .into_mesh()
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, shore)
            .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangent);
        self.prebuilt = Some(mesh);
    }

    pub(super) fn spawn(
        mut self,
        origin: Point,
        material: &Handle<NaturalSoil>,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        parent: Entity,
    ) {
        if let Some(mesh) = self.prebuilt.take() {
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material.clone()),
                ChildOf(parent),
            ));
            return;
        }
        if self.batch.indices.is_empty() {
            return;
        }
        // Both the five-metre texture and the shader's forty-metre domain warp
        // repeat across this phase, including when the render origin moves.
        let phase_x = origin.x.rem_euclid(UV_PHASE_METRES) as f32;
        let phase_z = origin.y.rem_euclid(UV_PHASE_METRES) as f32;
        let uv: Vec<_> = self
            .batch
            .positions
            .iter()
            .map(|[x, _, z]| [(x + phase_x) / REPEAT_METRES, (z + phase_z) / REPEAT_METRES])
            .collect();
        let tangent: Vec<_> = self
            .batch
            .normals
            .iter()
            .copied()
            .map(terrain_tangent)
            .collect();
        let mesh = self
            .batch
            .into_mesh()
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, self.shore)
            .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangent);
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            ChildOf(parent),
        ));
    }

    #[cfg(test)]
    pub(super) fn samples(&self) -> impl Iterator<Item = ([f32; 3], Tint, f32)> + '_ {
        self.batch
            .positions
            .iter()
            .zip(&self.batch.colors)
            .zip(&self.shore)
            .map(|((&point, &weights), depth)| (point, weights, depth[0]))
    }
}

#[cfg(test)]
#[allow(dead_code)]
pub(super) fn supports(tile: Tile) -> bool {
    supports_geology(tile, false)
}

pub(super) fn supports_geology(tile: Tile, geology_v3: bool) -> bool {
    tile.feature.is_none()
        && match tile.terrain {
            Terrain::Grass | Terrain::Forest | Terrain::Sand => true,
            Terrain::Rock => geology_v3,
            _ => false,
        }
}

#[derive(Clone, Copy)]
struct Sample {
    // Dry loam, litter, silt, and continuous grass.
    cover: Tint,
    pavement_edge: bool,
}

pub(super) struct Field {
    // The same finished tile centers contribute to both sides of a chunk seam.
    center: [[Sample; HALO_SIDE]; HALO_SIDE],
    geology_v3: bool,
}

impl Field {
    pub(super) fn is_geology_v3(&self) -> bool {
        self.geology_v3
    }

    #[cfg(test)]
    pub(super) fn sample(
        origin: Point,
        seed: u64,
        version: u32,
        climate_at: impl FnMut(Point) -> Option<ClimateSample>,
        tile_at: impl FnMut(Point) -> Tile,
        canopy_shelter: impl FnOnce() -> Option<WoodlandShelter>,
    ) -> Self {
        Self::sample_with_geology(
            origin,
            seed,
            version,
            false,
            climate_at,
            tile_at,
            canopy_shelter,
        )
    }

    pub(super) fn sample_with_geology(
        origin: Point,
        seed: u64,
        version: u32,
        geology_v3: bool,
        mut climate_at: impl FnMut(Point) -> Option<ClimateSample>,
        mut tile_at: impl FnMut(Point) -> Tile,
        canopy_shelter: impl FnOnce() -> Option<WoodlandShelter>,
    ) -> Self {
        let appearance = SoilAppearance::for_version(version);
        let mut read_shelter = Some(canopy_shelter);
        let mut shelter = None;
        Self {
            geology_v3,
            center: std::array::from_fn(|z| {
                std::array::from_fn(|x| {
                    let p = Point::new(origin.x + x as i32 - 1, origin.y + z as i32 - 1);
                    let tile = tile_at(p);
                    let cover = if supports_geology(tile, geology_v3) {
                        climate_at(p).map_or([0.0; 4], |climate| {
                            let shade =
                                if appearance.woodland_floor && tile.terrain == Terrain::Forest {
                                    if let Some(read) = read_shelter.take() {
                                        shelter = read();
                                    }
                                    Some(shelter.as_ref().map_or(0, |field| {
                                        field.at_local_quarters(
                                            (p.x - origin.x) * 4,
                                            (p.y - origin.y) * 4,
                                        )
                                    }))
                                } else {
                                    None
                                };
                            cover(
                                seed,
                                p,
                                tile.terrain,
                                climate,
                                appearance.fitted_turf,
                                shade,
                            )
                        })
                    } else {
                        [0.0; 4]
                    };
                    Sample {
                        cover,
                        pavement_edge: appearance.fitted_turf
                            && matches!(tile.terrain, Terrain::Road | Terrain::Pavement),
                    }
                })
            }),
        }
    }

    pub(super) fn at_corner(&self, x: usize, z: usize, shore_distance: f32) -> Corner {
        let samples = [
            self.center[z][x],
            self.center[z][x + 1],
            self.center[z + 1][x],
            self.center[z + 1][x + 1],
        ];
        let [nw, ne, sw, se] = samples.map(|s| s.cover);
        let cover: Tint = std::array::from_fn(|i| (nw[i] + ne[i]) + (sw[i] + se[i]));
        let total = cover.iter().sum::<f32>();
        let cover = if total > 0.0 {
            cover.map(|weight| weight / total)
        } else {
            [1.0, 0.0, 0.0, 0.0]
        };
        let bank = 1.0 - smooth(0.05, 3.7, shore_distance);
        let mut weights = cover.map(|weight| weight * (1.0 - bank));
        weights[2] += bank;
        let roadside = if samples.iter().any(|s| s.pavement_edge) {
            (weights[3] * 1.4).min(1.0)
        } else {
            0.0
        };
        Corner { weights, roadside }
    }
}

fn cover(
    seed: u64,
    p: Point,
    terrain: Terrain,
    climate: ClimateSample,
    fitted_turf: bool,
    woodland_shelter: Option<u8>,
) -> Tint {
    let detail = patch(seed ^ 0x7f3d_46b8_c761_40ae, p, 19) * 0.66
        + patch(seed ^ 0x0efe_978c_8200_b3a2, p, 7) * 0.34;
    let moisture = f32::from(climate.moisture)
        + (detail - 0.5) * 245.0
        + (500.0 - f32::from(climate.temperature)) * 0.18;
    let dry = 1.0 - smooth(320.0, 640.0, moisture);
    let damp = smooth(540.0, 810.0, moisture);
    match terrain {
        Terrain::Forest => {
            if let Some(shelter) = woodland_shelter {
                let shade = smooth(5.0, 75.0, f32::from(shelter));
                let humid = smooth(370.0, 720.0, moisture);
                let exposed = 1.0 - shade * (0.64 + humid * 0.36);
                let mineral = (0.11 + 0.42 * dry) * (0.80 + detail * 0.35) * exposed;
                let herbs = (0.04 + detail * 0.20) * exposed * (0.35 + humid * 0.65);
                [mineral, 1.0 - mineral - herbs, 0.0, herbs]
            } else {
                let mineral = dry * (detail * 0.26 + 0.08);
                let understory = (1.0 - dry) * detail * 0.28;
                [mineral, 1.0 - mineral - understory, 0.0, understory]
            }
        }
        Terrain::Sand => {
            let silt = 0.48 + damp * 0.47;
            let verge = (1.0 - dry) * 0.16;
            [
                (1.0 - silt) * (1.0 - verge),
                0.0,
                silt,
                (1.0 - silt) * verge,
            ]
        }
        Terrain::Grass => {
            // Vegetated pasture keeps a live and dormant sward even in dry
            // districts. Worn and dry patches expose the mineral layer.
            let (mineral, silt) = if fitted_turf {
                (0.024 + dry * (0.14 + detail * 0.24), damp * 0.08)
            } else {
                (dry * (0.52 + detail * 0.29), damp * 0.16)
            };
            [mineral, 0.0, silt, 1.0 - mineral - silt]
        }
        Terrain::Rock => {
            // Bare mineral / stratified bedrock substrate for v18 real-geology slopes & alpine crags.
            [0.94, 0.0, 0.06, 0.0]
        }
        _ => unreachable!("only eligible natural tiles contribute to the field"),
    }
}

fn patch(seed: u64, p: Point, step: i32) -> f32 {
    let x = p.x.div_euclid(step);
    let z = p.y.div_euclid(step);
    let dx = smooth(0.0, step as f32, p.x.rem_euclid(step) as f32);
    let dz = smooth(0.0, step as f32, p.y.rem_euclid(step) as f32);
    let at = |x, z| unit(visual_sample(seed, Point::new(x, z)) >> 16);
    let lerp = |a, b, w| a + (b - a) * w;
    let north = lerp(at(x, z), at(x + 1, z), dx);
    let south = lerp(at(x, z + 1), at(x + 1, z + 1), dx);
    lerp(north, south, dz)
}

fn smooth(lo: f32, hi: f32, value: f32) -> f32 {
    let t = ((value - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use worldgen::{
        ecology::{CanopyKind, CanopyStem},
        region::MoistureRegime,
    };

    #[test]
    fn woodland_organic_cover_follows_signed_shade_on_both_sides_of_a_seam() {
        let version = WOODLAND_FLOOR_REGION_GENERATOR_VERSION;
        let old = SoilAppearance::for_version(version - 1);
        let new = SoilAppearance::for_version(version);
        assert_eq!(old.fitted_turf, new.fitted_turf);
        assert!(!old.woodland_floor && new.woodland_floor);
        let moist = ClimateSample {
            temperature: 490,
            moisture: 610,
            regime: MoistureRegime::Mesic,
        };
        let forest = |_| Tile {
            terrain: Terrain::Forest,
            elevation: 140,
            feature: None,
        };
        let left = ChunkCoord::new(-2, -1);
        let right = ChunkCoord::new(-1, -1);
        let stem = CanopyStem {
            at: Point::new(-25, -22),
            kind: CanopyKind::Oak,
            variant: 43,
            maturity: 236,
        };
        let from = |coord: ChunkCoord| {
            Field::sample(
                coord.origin(),
                42,
                version,
                |_| Some(moist),
                forest,
                || Some(WoodlandShelter::from_canopy(coord, &[stem])),
            )
        };
        let a = from(left).at_corner(CHUNK_SIZE as usize, 2, 4.0);
        let b = from(right).at_corner(0, 2, 4.0);
        assert_eq!(a.weights, b.weights);
        let opening = Field::sample(left.origin(), 42, version, |_| Some(moist), forest, || None)
            .at_corner(CHUNK_SIZE as usize, 2, 4.0);
        assert!(a.weights[1] > opening.weights[1] + 0.10);
        assert!(a.weights[0] < opening.weights[0]);
        assert!((a.weights.iter().sum::<f32>() - 1.0).abs() < 0.000_01);
    }

    #[test]
    fn the_shelter_provider_runs_once_and_only_for_eligible_woodland() {
        let calls = Cell::new(0);
        let sample = |version, terrain| {
            Field::sample(
                Point::new(-24, 0),
                42,
                version,
                |_| {
                    Some(ClimateSample {
                        temperature: 550,
                        moisture: 430,
                        regime: MoistureRegime::Mesic,
                    })
                },
                |_| Tile {
                    terrain,
                    elevation: 135,
                    feature: None,
                },
                || {
                    calls.set(calls.get() + 1);
                    None
                },
            )
        };
        let version = WOODLAND_FLOOR_REGION_GENERATOR_VERSION;
        let earlier_grass = sample(version - 1, Terrain::Grass);
        let latest_grass = sample(version, Terrain::Grass);
        assert_eq!(
            earlier_grass.at_corner(2, 2, 4.0).weights,
            latest_grass.at_corner(2, 2, 4.0).weights,
        );
        let _ = sample(version - 1, Terrain::Forest);
        assert_eq!(calls.get(), 0);
        let _ = sample(version, Terrain::Forest);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn the_revised_grass_closes_dry_cover_and_follows_finished_edges() {
        let dry = ClimateSample {
            temperature: 653,
            moisture: 88,
            regime: MoistureRegime::Dry,
        };
        let tile = |p: Point| Tile {
            terrain: if p.x == 0 {
                Terrain::Pavement
            } else {
                Terrain::Grass
            },
            elevation: 145,
            feature: None,
        };
        let left = Point::new(-CHUNK_SIZE, -CHUNK_SIZE);
        let right = Point::new(0, -CHUNK_SIZE);
        let sample = |origin| {
            Field::sample(
                origin,
                42,
                LANDSCAPE_TURF_REGION_GENERATOR_VERSION,
                |_| Some(dry),
                tile,
                || None,
            )
        };
        let a = sample(left).at_corner(CHUNK_SIZE as usize, 7, 4.0);
        let b = sample(right).at_corner(0, 7, 4.0);
        assert_eq!(a.weights, b.weights);
        assert_eq!(a.roadside, b.roadside);
        assert!(a.roadside > 0.7 && (0.60..0.88).contains(&a.weights[3]));
        let old = Field::sample(left, 42, 0, |_| Some(dry), tile, || None);
        assert!(old.at_corner(CHUNK_SIZE as usize, 7, 4.0).weights[3] < 0.48);
        assert_eq!(old.at_corner(CHUNK_SIZE as usize, 7, 4.0).roadside, 0.0);
        assert_eq!(sample(left).at_corner(10, 7, 4.0).roadside, 0.0);
        let wet = sample(left).at_corner(CHUNK_SIZE as usize, 7, 0.0);
        assert_eq!(wet.weights, [0.0, 0.0, 1.0, 0.0]);
        assert_eq!(wet.roadside, 0.0);
    }

    #[test]
    fn the_same_ground_responds_to_climate_and_signed_banks() {
        let p = Point::new(94_984, 133_000);
        let dry = ClimateSample {
            temperature: 653,
            moisture: 88,
            regime: MoistureRegime::Dry,
        };
        let damp = ClimateSample {
            moisture: 848,
            regime: MoistureRegime::Damp,
            ..dry
        };
        let grass = cover(20261117, p, Terrain::Grass, dry, false, None);
        let humid_grass = cover(20261117, p, Terrain::Grass, damp, false, None);
        assert!(grass[0] > 0.52);
        assert!(humid_grass[3] > 0.8);
        assert!(cover(20261117, p, Terrain::Forest, damp, false, None)[1] > 0.7);

        let field = Field::sample(
            p,
            20261117,
            0,
            |_| Some(dry),
            |_| Tile {
                terrain: Terrain::Grass,
                elevation: 145,
                feature: None,
            },
            || None,
        );
        assert_eq!(field.at_corner(0, 0, 0.0).weights, [0.0, 0.0, 1.0, 0.0]);
        let inland = field.at_corner(0, 0, 4.0).weights;
        assert!(inland[0] > 0.52 && inland[2] < 0.01);
    }

    #[test]
    fn terrain_tangents_match_mikktspace_and_opengl_normal_polarity() {
        let mut geom = Geometry::default();
        geom.draw(
            Vec3::ZERO,
            [Corner {
                weights: [1.0, 0.0, 0.0, 0.0],
                roadside: 0.0,
            }; 4],
            [4.0; 9],
            false,
        );
        let mesh = geom
            .batch
            .into_mesh()
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 4]);
        let _ = mesh;
        // Reconstruct bitangent as in natural_soil.wesl: B = w * cross(N, T).
        for n in [
            Vec3::Y,
            Vec3::new(0.0, 0.8, 0.6).normalize(),
            Vec3::new(0.6, 0.8, 0.0).normalize(),
        ] {
            let along = Vec2::new(n.y, -n.x).normalize_or_zero();
            let t = Vec3::new(along.x, along.y, 0.0);
            let w = 1.0_f32;
            let b = w * n.cross(t);
            // OpenGL +G = up (-dP/dv) on XZ terrain means +B points toward -Z (north).
            assert!(
                b.z < -0.5,
                "expected -dP/dv north bitangent for n={n:?}, got {b:?}"
            );
        }
    }

    #[derive(Clone, Copy, Debug)]
    struct FtDistantGrassEnvelopeCpu {
        detail_strength: f32,
        macro_strength: f32,
        gust_phase: f32,
    }

    fn ft_distant_grass_envelope_cpu(
        world_xz: Vec2,
        wn_y: f32,
        cam_dist: f32,
        world_px_size: f32,
        grass_splat: f32,
        rock_blend: f32,
        arid_mask: f32,
        shore_dist: f32,
        snow_cover: f32,
        rut_dep: f32,
        puddle_w: f32,
        wind_time_raw: f32,
    ) -> FtDistantGrassEnvelopeCpu {
        let turf_mask = smooth(0.15, 0.56, grass_splat);
        let slope_keep = smooth(0.62, 0.86, wn_y) * (1.0 - smooth(0.08, 0.42, rock_blend));
        let dry_bank_keep = smooth(0.35, 2.2, shore_dist);
        let arid_keep = 1.0 - arid_mask.clamp(0.0, 1.0);
        let snow_keep = 1.0 - smooth(0.28, 0.72, snow_cover);
        let surface_keep =
            (1.0 - 0.75 * rut_dep.clamp(0.0, 1.0)) * (1.0 - smooth(0.15, 0.65, puddle_w));
        let habitat_mask =
            turf_mask * slope_keep * dry_bank_keep * arid_keep * snow_keep * surface_keep;

        let fg_fill = smooth(5.0, 18.0, cam_dist);
        let mid_bloom = smooth(16.0, 36.0, cam_dist);
        let far_grain_keep = 1.0 - smooth(95.0, 165.0, cam_dist);
        let far_macro_keep = 1.0 - smooth(175.0, 310.0, cam_dist);
        let nyquist_keep = 1.0 - smooth(0.11, 0.24, world_px_size);

        let base_ramp = 0.36 * fg_fill + (1.0 - 0.36 * fg_fill) * mid_bloom;
        let detail_strength = habitat_mask * base_ramp * far_grain_keep * nyquist_keep;
        let macro_strength = habitat_mask * base_ramp * far_macro_keep;
        let wind_t = wind_time_raw.max(0.0) % SOIL_GRASS_WIND_TIME_WRAP_SECS;
        let gust_phase =
            world_xz.x * 0.43 + world_xz.y * 0.31 + sward::phases(Point::new(0, 0), wind_t).x;
        FtDistantGrassEnvelopeCpu {
            detail_strength,
            macro_strength,
            gust_phase,
        }
    }

    #[test]
    fn natural_soil_and_grass_wind_wesl_compile_cleanly_and_meet_g4_budget() {
        use bevy::asset::uuid::Uuid;
        use bevy::shader::{
            Shader, ShaderCache, ShaderCacheError, ShaderCacheSource, ShaderDefVal,
        };
        use std::fs;
        use std::path::PathBuf;

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let soil_src = fs::read_to_string(root.join("assets/shaders/natural_soil.wesl"))
            .expect("read assets/shaders/natural_soil.wesl");
        let field_src = fs::read_to_string(root.join("assets/shaders/sward.wesl")).unwrap();
        let horizon_src =
            fs::read_to_string(root.join("assets/shaders/distant_cover.wesl")).unwrap();
        let grass_src = fs::read_to_string(
            root.join("crates/bevy_client/src/assembly_view/outdoors/grass_wind.wesl"),
        )
        .expect("read grass_wind.wesl");

        // 1. Strict G4 hygiene & zero extra texture bindings / taps.
        assert!(!soil_src.contains("fract(sin("));
        assert!(!grass_src.contains("fract(sin("));
        let soil_texture_decls = soil_src.matches("texture_2d<f32>").count();
        // 12 texture_2d bindings + 5 function-parameter type annotations = 17 total; zero new bindings.
        let binding_texture_decls = soil_src
            .lines()
            .filter(|l| l.contains("@binding(") && l.contains("texture_2d<f32>"))
            .count();
        assert_eq!(
            binding_texture_decls, 12,
            "natural_soil.wesl must add 0 new texture bindings (expected 12, got {binding_texture_decls}, total token count {soil_texture_decls})"
        );
        for b in 0..=18 {
            assert!(
                soil_src.contains(&format!("@binding({b})")),
                "natural_soil.wesl must preserve existing binding({b})"
            );
        }

        let dg_start = soil_src
            .find("fn ft_distant_grass_eval")
            .expect("ft_distant_grass_eval in natural_soil.wesl");
        let dg_end = soil_src[dg_start..]
            .find("@fragment")
            .expect("@fragment after ft_distant_grass_eval");
        assert!(
            !soil_src[dg_start..dg_start + dg_end].contains("textureSample"),
            "ft_distant_grass_eval must use strictly 0 texture taps"
        );

        let (soil_taps, soil_time_viols) =
            sandbox_world::frontier_critic_engine::audit_shader_source_g4(
                "natural_soil.wesl",
                &soil_src,
            );
        // Baseline runtime worst-case is <= 16 taps/px (static G4 upper bound is 18 <= 20 since
        // `!pure_cliff` vs `pure_cliff` mutual exclusion is not tracked statically); 0 taps added.
        assert!(
            soil_taps <= 18,
            "natural_soil.wesl static G4 tap bound must stay <= 18 (<= 20 limit, <= 16 runtime), got {soil_taps}"
        );
        assert!(
            soil_time_viols.is_empty(),
            "natural_soil.wesl unwrapped time violations: {soil_time_viols:?}"
        );

        let (grass_taps, grass_time_viols) =
            sandbox_world::frontier_critic_engine::audit_shader_source_g4(
                "grass_wind.wesl",
                &grass_src,
            );
        assert_eq!(grass_taps, 0);
        assert!(grass_time_viols.is_empty());

        // 2. Compile `natural_soil.wesl` through Bevy's WESL -> WGSL ShaderCache against Bevy 0.20 PBR stubs.
        let mut cache: ShaderCache<String, ()> =
            ShaderCache::new((), |_, source, _| match source {
                ShaderCacheSource::Wgsl(wgsl) => Ok(wgsl),
                _ => Err(ShaderCacheError::CreateShaderModule(
                    "expected wgsl output".into(),
                )),
            });

        let soil_pbr_stub = r#"
const STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT: u32 = 1u;
struct VertexOutput {
    position: vec4<f32>,
    world_position: vec4<f32>,
    world_normal: vec3<f32>,
    uv: vec2<f32>,
    uv_b: vec2<f32>,
    world_tangent: vec4<f32>,
    color: vec4<f32>,
};
struct FragmentOutput { @location(0) color: vec4<f32> };
struct StdMat {
    base_color: vec4<f32>,
    perceptual_roughness: f32,
    reflectance: vec3<f32>,
    flags: u32,
};
struct PbrInput {
    material: StdMat,
    world_normal: vec3<f32>,
    N: vec3<f32>,
    V: vec3<f32>,
    diffuse_occlusion: vec3<f32>,
};
struct ViewStub { world_position: vec3<f32>, mip_bias: f32, clip_from_view: mat4x4<f32> };
struct DirectionalLightStub { direction_to_light: vec3<f32> };
struct LightsStub {
    directional_lights: array<DirectionalLightStub, 1>,
    n_directional_lights: u32,
};
var<private> view: ViewStub;
var<private> lights: LightsStub;
fn pbr_input_from_vertex_output(_in: VertexOutput, _front: bool, _double: bool) -> PbrInput {
    var p: PbrInput;
    return p;
}
fn calculate_tbn_mikktspace(_n: vec3<f32>, _t: vec4<f32>) -> mat3x3<f32> {
    return mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0));
}
fn apply_pbr_lighting(p: PbrInput) -> vec4<f32> { return p.material.base_color; }
fn main_pass_post_lighting_processing(_p: PbrInput, c: vec4<f32>) -> vec4<f32> { return c; }
"#;
        let mask_src = fs::read_to_string(root.join("assets/shaders/crown_mask.wesl")).unwrap();
        let pre_src =
            fs::read_to_string(root.join("assets/shaders/distant_cover_prepass.wesl")).unwrap();
        let mask_id = AssetId::Uuid {
            uuid: Uuid::from_u128(0x31a0_0005),
        };
        cache.set_shader(
            mask_id,
            Shader::from_wesl(mask_src, "shaders/crown_mask.wesl"),
        );
        let field_id = AssetId::Uuid {
            uuid: Uuid::from_u128(0x31a0_0003),
        };
        cache.set_shader(field_id, Shader::from_wesl(field_src, "shaders/sward.wesl"));
        let standalone = |src: &str| {
            let shared = src
                .find("import package::shaders::sward")
                .expect("shared sward field");
            let group = src.find("@group(constants::MATERIAL_BIND_GROUP)").unwrap();
            format!(
                "{}{soil_pbr_stub}\n{}",
                &src[shared..group],
                src[group..].replace("constants::MATERIAL_BIND_GROUP", "3u")
            )
        };
        let standalone_soil_wesl = standalone(&soil_src);
        let soil_id = AssetId::Uuid {
            uuid: Uuid::from_u128(0x31a0_0001),
        };
        cache.set_shader(
            soil_id,
            Shader::from_wesl(standalone_soil_wesl, "shaders/natural_soil.wesl"),
        );
        let soil_wgsl = cache
            .get(0, soil_id, &[])
            .expect("natural_soil.wesl must compile cleanly to WGSL");
        assert!(soil_wgsl.contains("ft_distant_grass_eval"));
        assert!(soil_wgsl.contains("sss_glow"));
        assert!(soil_wgsl.contains("world_px_size"));

        let horizon_id = AssetId::Uuid {
            uuid: Uuid::from_u128(0x31a0_0004),
        };
        cache.set_shader(
            horizon_id,
            Shader::from_wesl(standalone(&horizon_src), "shaders/distant_cover.wesl"),
        );
        let horizon_wgsl = cache.get(0, horizon_id, &[]).expect("distant_cover.wesl");
        assert!(horizon_wgsl.contains("leaf_bed"));
        // Validate the masked prepass against the same helper as the colour
        // pass, including depth-only and motion/normal captures.
        let pre_id = AssetId::Uuid {
            uuid: Uuid::from_u128(0x31a0_0006),
        };
        let pre_stub = r#"
struct VertexOutput {
    uv: vec2<f32>, color: vec4<f32>, world_normal: vec3<f32>,
    world_position: vec4<f32>, previous_world_position: vec4<f32>,
};
struct FragmentOutput { @location(0) normal: vec4<f32>, @location(1) motion_vector: vec2<f32> };
struct View { unjittered_clip_from_world: mat4x4<f32> };
var<private> view: View;
var<private> previous_view_uniforms: View;
"#;
        let pre = &pre_src[pre_src.find("import package::shaders::crown_mask").unwrap()..];
        let (imports, body) = pre.split_at(pre.find("@group").unwrap());
        let depth = format!(
            "{imports}{pre_stub}{}",
            body.replace("constants::MATERIAL_BIND_GROUP", "3u")
        );
        cache.set_shader(
            pre_id,
            Shader::from_wesl(depth, "shaders/distant_cover_prepass.wesl"),
        );
        let defs = [
            "PREPASS_FRAGMENT",
            "MOTION_VECTOR_PREPASS",
            "NORMAL_PREPASS",
        ]
        .map(|name| ShaderDefVal::Bool(name.into(), true));
        let depth_wgsl = cache.get(0, pre_id, &[]).expect("depth-only foliage");
        let motion_wgsl = cache.get(0, pre_id, &defs).expect("moving view of foliage");
        for shader in [&horizon_wgsl, &depth_wgsl, &motion_wgsl] {
            assert!(shader.contains("discard"));
            assert_eq!(shader.matches("textureSampleGrad(").count(), 1);
        }

        // 3. Compile `grass_wind.wesl` in BOTH Forward and PREPASS_PIPELINE modes.
        let grass_stub = r#"
struct ViewStub { world_position: vec3<f32>, clip_from_view: mat4x4<f32>, view_from_world: mat4x4<f32> };
var<private> previous_view_uniforms: ViewStub;
var<private> view: ViewStub;
struct Vertex {
    @builtin(instance_index) instance_index: u32,
    position: vec3<f32>,
    normal: vec3<f32>,
    tangent: vec4<f32>,
    uv: vec2<f32>,
    uv_b: vec2<f32>,
    color: vec4<f32>,
};
alias UncompressedVertex = Vertex;
struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    world_position: vec4<f32>,
    previous_world_position: vec4<f32>,
    world_normal: vec3<f32>,
    world_tangent: vec4<f32>,
    uv: vec2<f32>,
    uv_b: vec2<f32>,
    color: vec4<f32>,
    unclipped_depth: f32,
    instance_index: u32,
    visibility_range_dither: i32,
};
fn decompress_vertex(v: Vertex, _idx: u32) -> Vertex { return v; }
fn get_world_from_local(_idx: u32) -> mat4x4<f32> {
    return mat4x4<f32>(
        vec4<f32>(1.0, 0.0, 0.0, 0.0),
        vec4<f32>(0.0, 1.0, 0.0, 0.0),
        vec4<f32>(0.0, 0.0, 1.0, 0.0),
        vec4<f32>(0.0, 0.0, 0.0, 1.0),
    );
}
fn get_previous_world_from_local(idx: u32) -> mat4x4<f32> { return get_world_from_local(idx); }
fn mesh_position_local_to_world(m: mat4x4<f32>, p: vec4<f32>) -> vec4<f32> { return m * p; }
fn mesh_normal_local_to_world(n: vec3<f32>, _idx: u32) -> vec3<f32> { return n; }
fn mesh_tangent_local_to_world(_m: mat4x4<f32>, t: vec4<f32>, _idx: u32) -> vec4<f32> { return t; }
fn position_world_to_clip(p: vec3<f32>) -> vec4<f32> { return vec4<f32>(p, 1.0); }
"#;
        let grass_body_idx = grass_src
            .find("@group(constants::MATERIAL_BIND_GROUP)")
            .expect("wind_params binding in grass_wind.wesl");
        let standalone_grass_wesl = format!(
            "{grass_stub}\n{}",
            grass_src[grass_body_idx..]
                .replace("constants::MATERIAL_BIND_GROUP", "3u")
                .replace("mesh_functions::", "")
        );
        let grass_id = AssetId::Uuid {
            uuid: Uuid::from_u128(0x31a0_0002),
        };
        cache.set_shader(
            grass_id,
            Shader::from_wesl(standalone_grass_wesl, "shaders/grass_wind.wesl"),
        );

        let forward_defs = [
            ShaderDefVal::Bool("VERTEX_POSITIONS".into(), true),
            ShaderDefVal::Bool("VERTEX_NORMALS".into(), true),
            ShaderDefVal::Bool("VERTEX_UVS_A".into(), true),
            ShaderDefVal::Bool("VERTEX_UVS_B".into(), true),
            ShaderDefVal::Bool("VERTEX_COLORS".into(), true),
        ];
        let grass_fwd_wgsl = cache
            .get(0, grass_id, &forward_defs)
            .expect("grass_wind.wesl Forward variant must compile cleanly");
        assert!(grass_fwd_wgsl.contains("fg_fade"));
        assert!(grass_fwd_wgsl.contains("settle_drop"));
        assert!(grass_fwd_wgsl.contains("ground_n"));

        let prepass_defs = [
            ShaderDefVal::Bool("PREPASS_PIPELINE".into(), true),
            ShaderDefVal::Bool("VERTEX_POSITIONS".into(), true),
            ShaderDefVal::Bool("VERTEX_NORMALS".into(), true),
            ShaderDefVal::Bool("NORMAL_PREPASS_OR_DEFERRED_PREPASS".into(), true),
            ShaderDefVal::Bool("MOTION_VECTOR_PREPASS".into(), true),
            ShaderDefVal::Bool("VERTEX_UVS_A".into(), true),
        ];
        let grass_prepass_wgsl = cache
            .get(0, grass_id, &prepass_defs)
            .expect("grass_wind.wesl PREPASS_PIPELINE variant must compile cleanly");
        assert!(grass_prepass_wgsl.contains("fg_fade"));
        assert!(grass_prepass_wgsl.contains("settle_drop"));
        assert!(grass_prepass_wgsl.contains("previous_world_position"));
    }

    #[test]
    fn ft_distant_grass_envelope_and_suppression_cpu_parity() {
        let eval_at = |dist: f32| {
            ft_distant_grass_envelope_cpu(
                Vec2::new(24.0, -13.0),
                1.0,
                dist,
                0.04,
                0.92,
                0.0,
                0.0,
                8.0,
                0.0,
                0.0,
                0.0,
                12.5,
            )
        };

        // Smooth FG -> Mid -> BG transition envelope:
        let close = eval_at(3.5);
        let under_fg = eval_at(12.0);
        let mid_bloom = eval_at(45.0);
        let far_taper = eval_at(130.0);
        let very_far = eval_at(170.0);

        assert_eq!(close.detail_strength, 0.0, "<= 5 m stays pure close scan");
        assert!(
            under_fg.detail_strength > 0.05 && under_fg.detail_strength < 0.40,
            "5..18 m gently fills undergrowth under Ring-1 cards: {}",
            under_fg.detail_strength
        );
        assert!(
            mid_bloom.detail_strength > 0.98,
            "18..95 m blooms to full lush distant grass: {}",
            mid_bloom.detail_strength
        );
        assert!(
            far_taper.detail_strength > 0.05 && far_taper.detail_strength < 0.90,
            "95..165 m smoothly attenuates high-frequency grain: {}",
            far_taper.detail_strength
        );
        assert_eq!(
            very_far.detail_strength, 0.0,
            ">= 165 m eliminates high-frequency spatial grain to prevent shimmer"
        );
        assert!(
            very_far.macro_strength > 0.5,
            "low-frequency rolling meadow wind sheen persists cleanly on distant hills"
        );

        // Clean suppression on non-grass, cliffs, submerged beds, arid rock, and deep snow:
        let non_grass = ft_distant_grass_envelope_cpu(
            Vec2::ZERO,
            1.0,
            45.0,
            0.04,
            0.14,
            0.0,
            0.0,
            8.0,
            0.0,
            0.0,
            0.0,
            5.0,
        );
        assert_eq!(non_grass.detail_strength, 0.0);
        assert_eq!(non_grass.macro_strength, 0.0);

        let cliff = ft_distant_grass_envelope_cpu(
            Vec2::ZERO,
            0.55,
            45.0,
            0.04,
            0.95,
            0.65,
            0.0,
            8.0,
            0.0,
            0.0,
            0.0,
            5.0,
        );
        assert_eq!(cliff.detail_strength, 0.0);

        let submerged = ft_distant_grass_envelope_cpu(
            Vec2::ZERO,
            1.0,
            45.0,
            0.04,
            0.95,
            0.0,
            0.0,
            0.1,
            0.0,
            0.0,
            0.0,
            5.0,
        );
        assert_eq!(submerged.detail_strength, 0.0);

        let arid = ft_distant_grass_envelope_cpu(
            Vec2::ZERO,
            1.0,
            45.0,
            0.04,
            0.95,
            0.0,
            1.0,
            8.0,
            0.0,
            0.0,
            0.0,
            5.0,
        );
        assert_eq!(arid.detail_strength, 0.0);

        let deep_snow = ft_distant_grass_envelope_cpu(
            Vec2::ZERO,
            1.0,
            45.0,
            0.04,
            0.95,
            0.0,
            0.0,
            8.0,
            0.78,
            0.0,
            0.0,
            5.0,
        );
        assert_eq!(deep_snow.detail_strength, 0.0);
        assert_eq!(deep_snow.macro_strength, 0.0);

        // Temporal stability: huge timestamps wrap strictly mod 3600 s with finite phase.
        let t_a = ft_distant_grass_envelope_cpu(
            Vec2::new(10.0, 20.0),
            1.0,
            45.0,
            0.04,
            0.95,
            0.0,
            0.0,
            8.0,
            0.0,
            0.0,
            0.0,
            42.5,
        );
        let t_b = ft_distant_grass_envelope_cpu(
            Vec2::new(10.0, 20.0),
            1.0,
            45.0,
            0.04,
            0.95,
            0.0,
            0.0,
            8.0,
            0.0,
            0.0,
            0.0,
            42.5 + 7.0 * SOIL_GRASS_WIND_TIME_WRAP_SECS,
        );
        assert!(t_a.gust_phase.is_finite());
        assert!((t_a.gust_phase - t_b.gust_phase).abs() < 1e-3);
    }

    #[test]
    fn soil_weather_season_packs_bounded_wind_clock_in_y_channel() {
        let mut world = Sandbox::new(42);
        let v0 = compute_soil_weather_season_vec(&world);
        assert!(
            (0.0..SOIL_GRASS_WIND_TIME_WRAP_SECS).contains(&v0.y),
            "wrapped wind time must stay in [0, 3600), got {}",
            v0.y
        );
        let origin = Point::new(-97_152, 294_048);
        let soil = sward::frame(world.seed(), origin, v0.y);
        assert_eq!(
            soil.zw(),
            sward::phases(origin, compute_soil_wind_time_secs(&world))
        );

        world.set_weather_override(Some(sandbox_world::WeatherKind::ColdSnap));
        let v_snow = compute_soil_weather_season_vec(&world);
        assert!(v_snow.z >= 0.30, "ColdSnap snow cover expected in .z");
        assert!((0.0..SOIL_GRASS_WIND_TIME_WRAP_SECS).contains(&v_snow.y));
    }
}
