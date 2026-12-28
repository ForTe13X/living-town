//! Seeded regional geography. One coordinate unit is one metre.
//!
//! The atlas stores settlement centers and vector corridors. A spatial index
//! selects local features for metre-resolution queries without allocating tiles.

mod climate;
mod county;
pub mod geology;
mod hydrology;
mod lakes;
pub(crate) mod network;
mod riparian;

use std::{
    collections::hash_map::DefaultHasher,
    fs::{self, File},
    hash::{Hash, Hasher},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};

use crate::{
    Point, Terrain,
    geom::{distance, distance_squared, in_corridor},
    landscape::noise,
    sample,
};
pub(crate) use climate::climate_sample_fast;
pub use climate::{CLIMATE_CELL_METRES, ClimateDetail, ClimateSample, MoistureRegime};
pub use county::{CountyRoadSegment, CountyRoadSummary};
pub use geology::{
    GEOLOGY_V3_MAX_CM, GeologySample, GeologyShowcaseKind, LithologyKind, WhittakerBiome,
};
pub use hydrology::RiverReachV2;
pub use lakes::{InlandWaterBody, Lake, ShoreSite, WaterBodyKind};

/// A failed write, flush or rename must not leave a half-written atlas or region
/// behind. Create exclusively so that a reused PID cannot overwrite a stale file.
pub(crate) fn publish_cache(
    path: &Path,
    tmp: &Path,
    write: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    struct Staged<'a>(Option<&'a Path>);
    impl Drop for Staged<'_> {
        fn drop(&mut self) {
            if let Some(tmp) = self.0 {
                let _ = fs::remove_file(tmp);
            }
        }
    }
    let file = File::create_new(tmp)?;
    let mut staged = Staged(Some(tmp));
    {
        let mut file = file;
        write(&mut file)?;
    }
    match fs::rename(tmp, path) {
        Ok(()) => {
            staged.0 = None;
            Ok(())
        }
        // On Windows another builder may have published and opened the
        // same deterministic payload first. Only accept an identical winner.
        Err(error) => {
            fn digest(path: &Path) -> std::io::Result<blake3::Hash> {
                let mut hasher = blake3::Hasher::new();
                std::io::copy(&mut File::open(path)?, &mut hasher)?;
                Ok(hasher.finalize())
            }
            if let Ok(winner) = digest(path)
                && digest(tmp).is_ok_and(|ours| ours == winner)
            {
                return Ok(());
            }
            Err(error)
        }
    }
}

fn read_array<const N: usize>(cur: &mut &[u8], context: &str) -> Result<[u8; N], String> {
    let (chunk, rest) = cur
        .split_first_chunk::<N>()
        .ok_or_else(|| format!("unexpected EOF in {context}"))?;
    *cur = rest;
    Ok(*chunk)
}

const ATLAS_CACHE_MAGIC: &[u8; 8] = b"SLATLAS1";
const ATLAS_CACHE_FORMAT_VERSION: u32 = 2;
const MAX_ATLAS_CACHE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ATLAS_PAYLOAD_BYTES: u64 = 128 * 1024 * 1024;
pub(crate) const DEFAULT_ATLAS_CACHE_DIR: &str = "local/cache";

pub const REGION_WIDTH: i32 = 240_000;
pub const REGION_HEIGHT: i32 = 600_000;
pub const REGION_MIN_X: i32 = -REGION_WIDTH / 2;
pub const REGION_MIN_Y: i32 = -REGION_HEIGHT / 2;
pub const REGION_AREA_KM2: u32 = (REGION_WIDTH / 1000 * (REGION_HEIGHT / 1000)) as u32;

const INDEX_CELL: i32 = 6_000;
const INDEX_COLUMNS: i32 = REGION_WIDTH / INDEX_CELL;
const INDEX_ROWS: i32 = REGION_HEIGHT / INDEX_CELL;

const RELIEF: u64 = 0xa0e7_d6c8_52a1_be2d;
const RIDGELINE: u64 = 0x0071_dd0d_6279_e5e6;
const MOISTURE: u64 = 0xbbf5_6ff2_3ba7_91dd;
const MOISTURE_SCALE: i32 = 19_000;
const FIELD: u64 = 0x63a2_dd3e_9361_5677;
const DEM_TILT: u64 = 0x51a7_39f1_82c4_0d29;
const DEM_SHAWNEE: u64 = 0x89c3_4f2e_11b7_a655;
const DEM_GLACIAL: u64 = 0xc3d0_98a1_4e77_231b;
const DEM_DETAIL: u64 = 0x2f4b_7e91_c03a_814d;

/// Exposed rock cliff threshold (permille slope = 42% = ~22.8 deg) for `v300`.
pub const ROCK_CLIFF_SLOPE_PERMILLE: u16 = 420;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandUse {
    Urban,
    Suburban,
    Town,
    Village,
    Cropland,
    Pasture,
    Woodland,
    Wetland,
    Water,
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum SettlementKind {
    Village,
    Town,
    Regional,
    Metro,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Settlement {
    pub id: u32,
    pub center: Point,
    pub kind: SettlementKind,
    pub radius: i32,
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum RoadClass {
    Local,
    Collector,
    Highway,
}

impl RoadClass {
    /// Half-width of the drivable corridor, measured from its centerline.
    pub const fn half_width_metres(self) -> i32 {
        match self {
            Self::Local => 3,
            Self::Collector => 5,
            Self::Highway => 8,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RoadLink {
    pub from: u32,
    pub to: u32,
    pub class: RoadClass,
    pub points: Vec<Point>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RiverSegment {
    pub from: Point,
    pub to: Point,
    pub width_m: u16,
}

impl RiverSegment {
    pub(crate) fn half_width_metres(self) -> i32 {
        i32::from(self.width_m.div_ceil(2))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RegionSample {
    pub terrain: Terrain,
    pub land_use: LandUse,
    /// A municipality with a catchment covering this point.
    pub settlement: Option<Settlement>,
    pub road: Option<RoadClass>,
    /// The water beneath an overlying road is still reported here.
    pub water: bool,
    pub elevation_m: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RegionSummary {
    pub area_km2: u32,
    pub metros: usize,
    pub regional_centers: usize,
    pub towns: usize,
    pub villages: usize,
    pub road_links: usize,
    pub road_metres: u64,
    pub river_segments: usize,
    pub river_metres: u64,
}

/// Mutable only during build. Neighboring queries project the same vectors.
pub struct RegionAtlas {
    seed: u64,
    pcg_v2: bool,
    macro_v2: bool,
    geology_v3: bool,
    settlements: Vec<Settlement>,
    road_links: Vec<RoadLink>,
    road_segments: Vec<(Point, Point, RoadClass)>,
    rivers: Vec<RiverSegment>,
    river_reaches_v2: Vec<RiverReachV2>,
    lakes: Vec<Lake>,
    inland_bodies: Vec<InlandWaterBody>,
    lake_drainage: Option<hydrology::LakeDrainage>,
    hydrology_v2: Option<hydrology::HydrologyModel>,
    bins: Vec<Bin>,
    county_index: county::CountySegmentIndex,
    climate: OnceLock<climate::ClimateGrid>,
}

#[derive(Default)]
struct Bin {
    settlements: Vec<usize>,
    roads: Vec<usize>,
    rivers: Vec<usize>,
    inland_bodies: Vec<usize>,
}

impl RegionAtlas {
    pub fn new(seed: u64) -> Self {
        Self::build(seed, Vec::new(), false)
    }

    pub fn with_lakes(seed: u64) -> Self {
        Self::build(seed, vec![Lake::eastern(seed)], false)
    }

    /// Build the eastern lake and level the connected drainage at its shore.
    pub fn with_connected_lakes(seed: u64) -> Self {
        Self::build(seed, vec![Lake::eastern(seed)], true)
    }

    /// Build a PCG v2 (`v300`) regional atlas with continuous 0–120 m DEM, priority-flood + D∞
    /// hydrology, inland lakes/kettles, aspect/season climate grid, and least-cost A* trunks.
    pub fn new_v2(seed: u64) -> Self {
        Self::build_v2_inner(seed, false, false)
    }

    /// Build an opt-in `v8e` (`macro_atlas_v2`) regional atlas with fBm fractal Great Lake
    /// shoreline, 36 glacial/reservoir inland lakes, calmer till-plain DEM with uncapped Shawnee
    /// ridges (`~245–305 m`), restored floodplain wetlands, seed-varied inset & clustered
    /// settlements, and weighted Chaikin-smoothed valley/town-following regional highways.
    pub fn new_macro_v2(seed: u64) -> Self {
        Self::build_v2_inner(seed, true, false)
    }

    /// Build a v18 real-geology (`--geology-v3`) regional atlas featuring `0–2,400 m` tectonic
    /// alpine peaks, 3D rock strata, upwind orographic rain-shadow deserts & redrock badlands,
    /// terraced river canyons, and 10 live Whittaker biomes. Leaves frozen `v215` bit-identical.
    pub fn new_geology_v3(seed: u64) -> Self {
        Self::build_v2_inner(seed, true, true)
    }

    fn build_v2_inner(seed: u64, macro_v2: bool, geology_v3: bool) -> Self {
        let eastern = if macro_v2 {
            Lake::eastern_macro_v2(seed)
        } else {
            Lake::eastern(seed)
        };
        let climate_grid = climate::ClimateGrid::new_v2(seed);
        let hydro = hydrology::HydrologyModel::build(seed, Some(&eastern), |pt| {
            let lake_dist = eastern.shore_distance(pt).saturating_mul(1);
            climate_grid.sample_detail(pt, 150, lake_dist).runoff_factor
        });
        let rivers: Vec<RiverSegment> = hydro.reaches.iter().map(|r| r.segment).collect();
        let mut river_reaches_v2 = hydro.reaches.clone();
        let mut inland_bodies = hydro.inland_bodies.clone();
        if macro_v2 {
            for reach in &mut river_reaches_v2 {
                if reach.strahler_order >= 2 {
                    reach.floodplain_margin_m = (reach.floodplain_margin_m + 420).clamp(480, 1_150);
                } else {
                    reach.floodplain_margin_m = (reach.floodplain_margin_m + 180).clamp(240, 620);
                }
            }
            let next_id = inland_bodies.iter().map(|b| b.id).max().unwrap_or(0) + 1;
            let seeded = lakes::seed_macro_inland_lakes(
                seed,
                &eastern,
                &river_reaches_v2,
                |pt| raw_dem_macro_v2_cm(seed, pt),
                next_id,
            );
            inland_bodies.extend(seeded);
        }

        let mut atlas = Self {
            seed,
            pcg_v2: true,
            macro_v2,
            geology_v3,
            settlements: Vec::new(),
            road_links: Vec::new(),
            road_segments: Vec::new(),
            rivers,
            river_reaches_v2,
            lakes: vec![eastern],
            inland_bodies,
            lake_drainage: None,
            hydrology_v2: Some(hydro),
            climate: OnceLock::new(),
            bins: (0..INDEX_COLUMNS * INDEX_ROWS)
                .map(|_| Bin::default())
                .collect(),
            county_index: county::CountySegmentIndex {
                segments: Vec::new(),
                road_bins: rustc_hash::FxHashMap::default(),
            },
        };
        let _ = atlas.climate.set(climate_grid);
        for (index, reach) in atlas.river_reaches_v2.iter().enumerate() {
            let half_width = reach.segment.half_width_metres();
            for bin in bins_between(
                reach.segment.from,
                reach.segment.to,
                half_width + reach.floodplain_margin_m,
            ) {
                atlas.bins[bin].rivers.push(index);
            }
        }
        for (index, body) in atlas.inland_bodies.iter().enumerate() {
            let r = body.radius_m + 64;
            for bin in bins_between(
                Point::new(body.center.x - r, body.center.y - r),
                Point::new(body.center.x + r, body.center.y + r),
                0,
            ) {
                atlas.bins[bin].inland_bodies.push(index);
            }
        }
        if macro_v2 {
            atlas.settlements = network::settlements_macro_v2(&atlas);
            atlas.road_links = network::roads_macro_v2(&atlas, &atlas.settlements);
        } else {
            atlas.settlements = network::settlements(&atlas);
            atlas.road_links = network::roads_v2(&atlas, &atlas.settlements);
        }
        atlas.rebuild_spatial_bins();
        atlas.county_index = county::CountySegmentIndex::build(&atlas);
        atlas
    }

    fn build(seed: u64, lakes: Vec<Lake>, connect_lakes: bool) -> Self {
        let mut atlas = Self {
            seed,
            pcg_v2: false,
            macro_v2: false,
            geology_v3: false,
            settlements: Vec::new(),
            road_links: Vec::new(),
            road_segments: Vec::new(),
            rivers: hydrology::channels(seed),
            river_reaches_v2: Vec::new(),
            lakes,
            inland_bodies: Vec::new(),
            lake_drainage: None,
            hydrology_v2: None,
            climate: OnceLock::new(),
            bins: (0..INDEX_COLUMNS * INDEX_ROWS)
                .map(|_| Bin::default())
                .collect(),
            county_index: county::CountySegmentIndex {
                segments: Vec::new(),
                road_bins: rustc_hash::FxHashMap::default(),
            },
        };
        for (index, river) in atlas.rivers.iter().enumerate() {
            let half_width = river.half_width_metres();
            for bin in bins_between(river.from, river.to, half_width + hydrology::FLOOD_MARGIN) {
                atlas.bins[bin].rivers.push(index);
            }
        }
        if connect_lakes && let Some(lake) = atlas.lakes.first_mut() {
            atlas.lake_drainage = Some(hydrology::LakeDrainage::fit(
                lake,
                &atlas.rivers,
                &atlas.bins,
            ));
        }
        atlas.settlements = network::settlements(&atlas);
        atlas.road_links = network::roads(seed, &atlas.settlements, &atlas.lakes);
        atlas.rebuild_spatial_bins();
        atlas.county_index = county::CountySegmentIndex::build(&atlas);
        atlas
    }

    fn rebuild_spatial_bins(&mut self) {
        self.bins = (0..INDEX_COLUMNS * INDEX_ROWS)
            .map(|_| Bin::default())
            .collect();
        self.road_segments.clear();
        for (index, river) in self.rivers.iter().enumerate() {
            let half_width = river.half_width_metres();
            let margin = self
                .river_reaches_v2
                .get(index)
                .map_or(hydrology::FLOOD_MARGIN, |r| r.floodplain_margin_m);
            for bin in bins_between(river.from, river.to, half_width + margin) {
                self.bins[bin].rivers.push(index);
            }
        }
        for (index, body) in self.inland_bodies.iter().enumerate() {
            let r = body.radius_m + 64;
            for bin in bins_between(
                Point::new(body.center.x - r, body.center.y - r),
                Point::new(body.center.x + r, body.center.y + r),
                0,
            ) {
                self.bins[bin].inland_bodies.push(index);
            }
        }
        for (index, settlement) in self.settlements.iter().enumerate() {
            for bin in bins_between(settlement.center, settlement.center, settlement.radius) {
                self.bins[bin].settlements.push(index);
            }
        }
        for link in &self.road_links {
            for points in link.points.windows(2) {
                let [from, to] = [points[0], points[1]];
                let index = self.road_segments.len();
                self.road_segments.push((from, to, link.class));
                for bin in bins_between(from, to, link.class.half_width_metres()) {
                    self.bins[bin].roads.push(index);
                }
            }
        }
    }

    pub fn cache_path(cache_dir: impl AsRef<Path>, seed: u64, version: u32) -> PathBuf {
        cache_dir
            .as_ref()
            .join(format!("atlas-{seed}-v{version}.bin"))
    }

    pub fn cache_path_with_features(
        cache_dir: impl AsRef<Path>,
        seed: u64,
        version: u32,
        features_tag: Option<u64>,
    ) -> PathBuf {
        match features_tag {
            None => Self::cache_path(cache_dir, seed, version),
            Some(tag) => cache_dir
                .as_ref()
                .join(format!("atlas-{seed}-v{version}-f{tag:08x}.bin")),
        }
    }

    /// Loads a version- and BLAKE3-verified `RegionAtlas` from `cache_dir/atlas-<seed>-v<version>.bin`,
    /// or builds it and writes the cache atomically. Corrupt, truncated, or mismatched cache files
    /// are logged, unlinked, and rebuilt seamlessly from `seed`.
    pub fn load_or_build_cached(
        seed: u64,
        lakes: bool,
        connect_lakes: bool,
        version: u32,
        cache_dir: impl AsRef<Path>,
    ) -> Self {
        let is_v2 = version >= crate::regional::PCG_V2_REGION_GENERATOR_VERSION;
        Self::load_or_build_cached_with_tag(
            seed,
            lakes,
            connect_lakes,
            is_v2,
            version,
            None,
            cache_dir,
        )
    }

    pub fn load_or_build_cached_with_tag(
        seed: u64,
        lakes: bool,
        connect_lakes: bool,
        is_v2: bool,
        version: u32,
        features_tag: Option<u64>,
        cache_dir: impl AsRef<Path>,
    ) -> Self {
        Self::load_or_build_cached_with_mode(
            seed,
            lakes,
            connect_lakes,
            is_v2,
            false,
            false,
            version,
            features_tag,
            cache_dir,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn load_or_build_cached_with_mode(
        seed: u64,
        lakes: bool,
        connect_lakes: bool,
        is_v2: bool,
        macro_v2: bool,
        geology_v3: bool,
        version: u32,
        features_tag: Option<u64>,
        cache_dir: impl AsRef<Path>,
    ) -> Self {
        let mode_tag = if geology_v3 {
            5u8
        } else if macro_v2 {
            4u8
        } else if is_v2 {
            3u8
        } else {
            match (lakes, connect_lakes) {
                (false, _) => 0u8,
                (true, false) => 1u8,
                (true, true) => 2u8,
            }
        };
        let path = Self::cache_path_with_features(&cache_dir, seed, version, features_tag);
        match Self::try_load_cached(&path, seed, version, mode_tag) {
            Ok(atlas) => return atlas,
            Err(reason) => {
                if path.exists() {
                    eprintln!(
                        "[worldgen] invalid region atlas cache {}: {reason}; removing and rebuilding",
                        path.display()
                    );
                    let _ = fs::remove_file(&path);
                }
            }
        }
        let atlas = if geology_v3 {
            Self::new_geology_v3(seed)
        } else if macro_v2 {
            Self::new_macro_v2(seed)
        } else if is_v2 {
            Self::new_v2(seed)
        } else {
            Self::build(
                seed,
                if lakes {
                    vec![Lake::eastern(seed)]
                } else {
                    Vec::new()
                },
                connect_lakes,
            )
        };
        if let Err(err) = atlas.save_cached(&path, version, mode_tag) {
            eprintln!(
                "[worldgen] failed to write region atlas cache {}: {err}",
                path.display()
            );
        }
        atlas
    }

    fn try_load_cached(
        path: &Path,
        expected_seed: u64,
        expected_version: u32,
        expected_mode: u8,
    ) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let mut raw = Vec::new();
        file.take(MAX_ATLAS_CACHE_BYTES + 1)
            .read_to_end(&mut raw)
            .map_err(|e| e.to_string())?;
        if raw.len() as u64 > MAX_ATLAS_CACHE_BYTES {
            return Err("cache file exceeds size cap".into());
        }
        const HEADER_LEN: usize = 8 + 4 + 8 + 4 + 1 + 8 + 32;
        if raw.len() < HEADER_LEN {
            return Err("truncated cache header".into());
        }
        let mut hdr = raw.as_slice();
        let magic = read_array::<8>(&mut hdr, "cache header")?;
        if &magic != ATLAS_CACHE_MAGIC {
            return Err("bad cache magic".into());
        }
        let format_ver = u32::from_le_bytes(read_array::<4>(&mut hdr, "cache header")?);
        if format_ver != ATLAS_CACHE_FORMAT_VERSION {
            return Err(format!("unsupported cache format {format_ver}"));
        }
        let seed = u64::from_le_bytes(read_array::<8>(&mut hdr, "cache header")?);
        let version = u32::from_le_bytes(read_array::<4>(&mut hdr, "cache header")?);
        let mode_tag = read_array::<1>(&mut hdr, "cache header")?[0];
        if seed != expected_seed || version != expected_version || mode_tag != expected_mode {
            return Err(format!(
                "header mismatch (got seed={seed} version={version} mode={mode_tag})"
            ));
        }
        let payload_len = u64::from_le_bytes(read_array::<8>(&mut hdr, "cache header")?);
        let expected_hash = read_array::<32>(&mut hdr, "cache header")?;
        let compressed = hdr;
        if compressed.len() as u64 != payload_len {
            return Err("truncated or trailing cache payload".into());
        }
        let actual_hash = blake3::hash(compressed);
        if actual_hash.as_bytes() != &expected_hash {
            return Err("BLAKE3 integrity check failed".into());
        }
        let mut decoder = ZlibDecoder::new(compressed).take(MAX_ATLAS_PAYLOAD_BYTES + 1);
        let mut decompressed = Vec::new();
        decoder
            .read_to_end(&mut decompressed)
            .map_err(|e| format!("zlib decode error: {e}"))?;
        if decompressed.len() as u64 > MAX_ATLAS_PAYLOAD_BYTES {
            return Err("decompressed payload exceeds size cap".into());
        }
        Self::decode_binary(
            &decompressed,
            expected_seed,
            expected_mode == 4,
            expected_mode == 5,
        )
    }

    fn save_cached(&self, path: &Path, version: u32, mode_tag: u8) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = self.encode_binary();
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&payload)?;
        let compressed = encoder.finish()?;
        let hash = blake3::hash(&compressed);
        static ATLAS_CACHE_TMP_SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = ATLAS_CACHE_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut tid_hasher = DefaultHasher::new();
        std::thread::current().id().hash(&mut tid_hasher);
        let tid_nonce = tid_hasher.finish() & 0xffff_ffff;
        let tmp_path = path.with_extension(format!(
            "bin.tmp.{}.{}.{:08x}",
            std::process::id(),
            seq,
            tid_nonce
        ));
        publish_cache(path, &tmp_path, |file| {
            file.write_all(ATLAS_CACHE_MAGIC)?;
            file.write_all(&ATLAS_CACHE_FORMAT_VERSION.to_le_bytes())?;
            file.write_all(&self.seed.to_le_bytes())?;
            file.write_all(&version.to_le_bytes())?;
            file.write_all(&[mode_tag])?;
            file.write_all(&(compressed.len() as u64).to_le_bytes())?;
            file.write_all(hash.as_bytes())?;
            file.write_all(&compressed)?;
            file.sync_all()
        })
    }

    fn encode_binary(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(2 * 1024 * 1024);
        let write_pt = |out: &mut Vec<u8>, p: Point| {
            out.extend_from_slice(&p.x.to_le_bytes());
            out.extend_from_slice(&p.y.to_le_bytes());
        };
        out.extend_from_slice(&(self.settlements.len() as u32).to_le_bytes());
        for s in &self.settlements {
            out.extend_from_slice(&s.id.to_le_bytes());
            write_pt(&mut out, s.center);
            out.push(match s.kind {
                SettlementKind::Village => 0,
                SettlementKind::Town => 1,
                SettlementKind::Regional => 2,
                SettlementKind::Metro => 3,
            });
            out.extend_from_slice(&s.radius.to_le_bytes());
        }
        out.extend_from_slice(&(self.road_links.len() as u32).to_le_bytes());
        for r in &self.road_links {
            out.extend_from_slice(&r.from.to_le_bytes());
            out.extend_from_slice(&r.to.to_le_bytes());
            out.push(match r.class {
                RoadClass::Local => 0,
                RoadClass::Collector => 1,
                RoadClass::Highway => 2,
            });
            out.extend_from_slice(&(r.points.len() as u32).to_le_bytes());
            for &p in &r.points {
                write_pt(&mut out, p);
            }
        }
        out.extend_from_slice(&(self.rivers.len() as u32).to_le_bytes());
        for r in &self.rivers {
            write_pt(&mut out, r.from);
            write_pt(&mut out, r.to);
            out.extend_from_slice(&r.width_m.to_le_bytes());
        }
        out.extend_from_slice(&(self.lakes.len() as u32).to_le_bytes());
        for l in &self.lakes {
            out.extend_from_slice(&l.id.to_le_bytes());
            out.extend_from_slice(&l.surface_elevation_m.to_le_bytes());
            out.extend_from_slice(&l.seed.to_le_bytes());
            out.extend_from_slice(&l.first_y.to_le_bytes());
            out.extend_from_slice(&l.last_y.to_le_bytes());
            out.extend_from_slice(&l.west_limit.to_le_bytes());
            for w in l.widths {
                out.extend_from_slice(&w.to_le_bytes());
            }
            out.extend_from_slice(&l.area_square_metres.to_le_bytes());
        }
        match &self.lake_drainage {
            None => out.push(0),
            Some(d) => {
                out.push(1);
                out.extend_from_slice(&(d.reaches.len() as u32).to_le_bytes());
                for &b in &d.reaches {
                    out.push(u8::from(b));
                }
                out.extend_from_slice(&d.first_contact.to_le_bytes());
                out.extend_from_slice(&d.last_contact.to_le_bytes());
                out.extend_from_slice(&d.pool_latitude.to_le_bytes());
            }
        }
        out.extend_from_slice(&(self.county_index.segments.len() as u32).to_le_bytes());
        for seg in &self.county_index.segments {
            write_pt(&mut out, seg.from);
            write_pt(&mut out, seg.to);
        }
        out.push(u8::from(self.pcg_v2));
        out.extend_from_slice(&(self.river_reaches_v2.len() as u32).to_le_bytes());
        for reach in &self.river_reaches_v2 {
            write_pt(&mut out, reach.segment.from);
            write_pt(&mut out, reach.segment.to);
            out.extend_from_slice(&reach.segment.width_m.to_le_bytes());
            out.push(reach.strahler_order);
            out.extend_from_slice(&reach.discharge_units.to_le_bytes());
            out.extend_from_slice(&reach.start_stage_cm.to_le_bytes());
            out.extend_from_slice(&reach.end_stage_cm.to_le_bytes());
            out.extend_from_slice(&reach.floodplain_margin_m.to_le_bytes());
        }
        out.extend_from_slice(&(self.inland_bodies.len() as u32).to_le_bytes());
        for body in &self.inland_bodies {
            out.extend_from_slice(&body.id.to_le_bytes());
            out.push(match body.kind {
                WaterBodyKind::EasternLake => 0,
                WaterBodyKind::InlandLake => 1,
                WaterBodyKind::GlacialKettle => 2,
                WaterBodyKind::Pond => 3,
                WaterBodyKind::Wetland => 4,
            });
            write_pt(&mut out, body.center);
            out.extend_from_slice(&body.radius_m.to_le_bytes());
            out.extend_from_slice(&body.raw_floor_cm.to_le_bytes());
            out.extend_from_slice(&body.spill_cm.to_le_bytes());
            out.extend_from_slice(&body.pool_stage_cm.to_le_bytes());
            out.extend_from_slice(&body.area_m2.to_le_bytes());
            out.extend_from_slice(&body.seed.to_le_bytes());
        }
        match &self.hydrology_v2 {
            None => out.push(0),
            Some(hydro) => {
                out.push(1);
                hydro.encode_into(&mut out);
            }
        }
        out
    }

    fn decode_binary(
        data: &[u8],
        seed: u64,
        macro_v2: bool,
        geology_v3: bool,
    ) -> Result<Self, String> {
        let mut cur = data;
        let read_u8 = |cur: &mut &[u8]| -> Result<u8, String> {
            Ok(read_array::<1>(cur, "atlas payload")?[0])
        };
        let read_u16 = |cur: &mut &[u8]| -> Result<u16, String> {
            Ok(u16::from_le_bytes(read_array::<2>(cur, "atlas payload")?))
        };
        let read_u32 = |cur: &mut &[u8]| -> Result<u32, String> {
            Ok(u32::from_le_bytes(read_array::<4>(cur, "atlas payload")?))
        };
        let read_i32 = |cur: &mut &[u8]| -> Result<i32, String> {
            Ok(i32::from_le_bytes(read_array::<4>(cur, "atlas payload")?))
        };
        let read_u64 = |cur: &mut &[u8]| -> Result<u64, String> {
            Ok(u64::from_le_bytes(read_array::<8>(cur, "atlas payload")?))
        };
        let read_f32 = |cur: &mut &[u8]| -> Result<f32, String> {
            Ok(f32::from_le_bytes(read_array::<4>(cur, "atlas payload")?))
        };
        let read_pt = |cur: &mut &[u8]| -> Result<Point, String> {
            Ok(Point::new(read_i32(cur)?, read_i32(cur)?))
        };

        let s_len = read_u32(&mut cur)? as usize;
        let mut settlements = Vec::with_capacity(s_len.min(4096));
        for _ in 0..s_len {
            let id = read_u32(&mut cur)?;
            let center = read_pt(&mut cur)?;
            let kind = match read_u8(&mut cur)? {
                0 => SettlementKind::Village,
                1 => SettlementKind::Town,
                2 => SettlementKind::Regional,
                3 => SettlementKind::Metro,
                k => return Err(format!("invalid settlement kind {k}")),
            };
            let radius = read_i32(&mut cur)?;
            settlements.push(Settlement {
                id,
                center,
                kind,
                radius,
            });
        }

        let r_len = read_u32(&mut cur)? as usize;
        let mut road_links = Vec::with_capacity(r_len.min(16384));
        for _ in 0..r_len {
            let from = read_u32(&mut cur)?;
            let to = read_u32(&mut cur)?;
            let class = match read_u8(&mut cur)? {
                0 => RoadClass::Local,
                1 => RoadClass::Collector,
                2 => RoadClass::Highway,
                c => return Err(format!("invalid road class {c}")),
            };
            let p_len = read_u32(&mut cur)? as usize;
            let mut points = Vec::with_capacity(p_len.min(4096));
            for _ in 0..p_len {
                points.push(read_pt(&mut cur)?);
            }
            road_links.push(RoadLink {
                from,
                to,
                class,
                points,
            });
        }

        let rv_len = read_u32(&mut cur)? as usize;
        let mut rivers = Vec::with_capacity(rv_len.min(8192));
        for _ in 0..rv_len {
            rivers.push(RiverSegment {
                from: read_pt(&mut cur)?,
                to: read_pt(&mut cur)?,
                width_m: read_u16(&mut cur)?,
            });
        }

        let l_len = read_u32(&mut cur)? as usize;
        let mut lakes = Vec::with_capacity(l_len.min(16));
        for _ in 0..l_len {
            let id = read_u32(&mut cur)?;
            let surface_elevation_m = read_u16(&mut cur)?;
            let l_seed = read_u64(&mut cur)?;
            let first_y = read_i32(&mut cur)?;
            let last_y = read_i32(&mut cur)?;
            let west_limit = read_i32(&mut cur)?;
            let mut widths = [0i32; 15];
            for slot in &mut widths {
                *slot = read_i32(&mut cur)?;
            }
            let area_square_metres = read_u64(&mut cur)?;
            lakes.push(Lake {
                id,
                surface_elevation_m,
                seed: l_seed,
                first_y,
                last_y,
                west_limit,
                widths,
                area_square_metres,
                fractal_macro: macro_v2,
            });
        }

        let lake_drainage = match read_u8(&mut cur)? {
            0 => None,
            1 => {
                let d_len = read_u32(&mut cur)? as usize;
                let mut reaches = Vec::with_capacity(d_len.min(8192));
                for _ in 0..d_len {
                    reaches.push(read_u8(&mut cur)? != 0);
                }
                let first_contact = read_i32(&mut cur)?;
                let last_contact = read_i32(&mut cur)?;
                let pool_latitude = read_i32(&mut cur)?;
                Some(hydrology::LakeDrainage {
                    reaches,
                    first_contact,
                    last_contact,
                    pool_latitude,
                })
            }
            flag => return Err(format!("invalid lake_drainage flag {flag}")),
        };

        let c_len = read_u32(&mut cur)? as usize;
        let mut segments = Vec::with_capacity(c_len.min(200_000));
        for _ in 0..c_len {
            segments.push(CountyRoadSegment {
                from: read_pt(&mut cur)?,
                to: read_pt(&mut cur)?,
            });
        }
        let pcg_v2 = read_u8(&mut cur)? != 0;
        let rv2_len = read_u32(&mut cur)? as usize;
        let mut river_reaches_v2 = Vec::with_capacity(rv2_len.min(16384));
        for _ in 0..rv2_len {
            river_reaches_v2.push(RiverReachV2 {
                segment: RiverSegment {
                    from: read_pt(&mut cur)?,
                    to: read_pt(&mut cur)?,
                    width_m: read_u16(&mut cur)?,
                },
                strahler_order: read_u8(&mut cur)?,
                discharge_units: read_f32(&mut cur)?,
                start_stage_cm: read_i32(&mut cur)?,
                end_stage_cm: read_i32(&mut cur)?,
                floodplain_margin_m: read_i32(&mut cur)?,
            });
        }
        let ib_len = read_u32(&mut cur)? as usize;
        let mut inland_bodies = Vec::with_capacity(ib_len.min(4096));
        for _ in 0..ib_len {
            let id = read_u32(&mut cur)?;
            let kind = match read_u8(&mut cur)? {
                0 => WaterBodyKind::EasternLake,
                1 => WaterBodyKind::InlandLake,
                2 => WaterBodyKind::GlacialKettle,
                3 => WaterBodyKind::Pond,
                4 => WaterBodyKind::Wetland,
                k => return Err(format!("invalid water body kind {k}")),
            };
            let center = read_pt(&mut cur)?;
            let radius_m = read_i32(&mut cur)?;
            let raw_floor_cm = read_i32(&mut cur)?;
            let spill_cm = read_i32(&mut cur)?;
            let pool_stage_cm = read_i32(&mut cur)?;
            let area_m2 = read_u64(&mut cur)?;
            let b_seed = read_u64(&mut cur)?;
            inland_bodies.push(InlandWaterBody {
                id,
                kind,
                center,
                radius_m,
                raw_floor_cm,
                spill_cm,
                pool_stage_cm,
                area_m2,
                seed: b_seed,
            });
        }
        let hydrology_v2 = match read_u8(&mut cur)? {
            0 => None,
            1 => Some(hydrology::HydrologyModel::decode_from(
                &mut cur,
                river_reaches_v2.clone(),
                inland_bodies.clone(),
            )?),
            flag => return Err(format!("invalid hydrology_v2 flag {flag}")),
        };
        if !cur.is_empty() {
            return Err("trailing bytes in atlas payload".into());
        }

        let mut atlas = Self {
            seed,
            pcg_v2,
            macro_v2,
            geology_v3,
            settlements,
            road_links,
            road_segments: Vec::new(),
            rivers,
            river_reaches_v2,
            lakes,
            inland_bodies,
            lake_drainage,
            hydrology_v2,
            bins: Vec::new(),
            county_index: county::CountySegmentIndex::from_segments(segments),
            climate: OnceLock::new(),
        };
        atlas.rebuild_spatial_bins();
        Ok(atlas)
    }

    pub const fn contains(point: Point) -> bool {
        point.x >= REGION_MIN_X
            && point.y >= REGION_MIN_Y
            && point.x < REGION_MIN_X + REGION_WIDTH
            && point.y < REGION_MIN_Y + REGION_HEIGHT
    }

    pub const fn seed(&self) -> u64 {
        self.seed
    }

    pub const fn is_macro_v2(&self) -> bool {
        self.macro_v2
    }

    pub const fn is_geology_v3(&self) -> bool {
        self.geology_v3
    }

    /// Authoritative maximum DEM elevation in centimetres for this atlas mode.
    pub const fn dem_max_cm(&self) -> i32 {
        if self.geology_v3 {
            geology::GEOLOGY_V3_MAX_CM
        } else if self.macro_v2 {
            34_000
        } else {
            12_000
        }
    }

    pub const fn is_pcg_v2(&self) -> bool {
        self.pcg_v2
    }

    /// Fast spatial-bin road lookup without running DEM, hydrology, or climate evaluation.
    pub fn has_road_at(&self, point: Point) -> bool {
        if !Self::contains(point) {
            return false;
        }
        let bin = self.bin(point);
        bin.roads.iter().any(|&index| {
            let (from, to, class) = self.road_segments[index];
            in_corridor(point, from, to, class.half_width_metres())
        })
    }

    /// Long-run climate at a regional metre coordinate. Land use and hydrology are
    /// projected separately. The shared lattice is built on the first valid query.
    pub fn climate_at(&self, point: Point) -> Option<ClimateSample> {
        Self::contains(point).then(|| {
            if self.geology_v3 {
                let g = geology::sample_geology(self.seed, point);
                let moisture = (g.moisture_01 * 1000.0).round().clamp(0.0, 1000.0) as u16;
                let temperature =
                    ((g.temperature_c + 15.0) * 20.0).round().clamp(0.0, 1000.0) as u16;
                ClimateSample {
                    temperature,
                    moisture,
                    regime: MoistureRegime::classify(moisture),
                }
            } else {
                self.climate_grid().sample(point)
            }
        })
    }

    /// P3.4 seasonal, aspect, wind, and lake-moderated climate query (`season_day: 0..365`).
    pub fn climate_detail_at(&self, point: Point, season_day: u16) -> Option<ClimateDetail> {
        Self::contains(point).then(|| {
            let lake_dist = self
                .lakes
                .iter()
                .map(|l| l.shore_distance(point))
                .min()
                .unwrap_or(10_000);
            self.climate_grid()
                .sample_detail(point, season_day, lake_dist)
        })
    }

    fn climate_grid(&self) -> &climate::ClimateGrid {
        self.climate.get_or_init(|| {
            if self.pcg_v2 {
                climate::ClimateGrid::new_v2(self.seed)
            } else {
                climate::ClimateGrid::new(self.seed)
            }
        })
    }

    /// Continuous regional DEM height in centimetres (`0..=12_000` cm = 0–120 m in `v300`).
    pub fn base_height_cm(&self, point: Point) -> i32 {
        self.base_height_cm_with_cliff_hint(point).0
    }

    /// Continuous DEM height paired with a conservative flag indicating whether `terrain_slope_permille`
    /// at `point` could mathematically reach `ROCK_CLIFF_SLOPE_PERMILLE`. When `false`, the slope is
    /// provably `<= 125 permille < 420` so callers can skip 4 neighbor DEM lookups bit-exactly.
    fn base_height_cm_with_cliff_hint(&self, point: Point) -> (i32, bool) {
        if !Self::contains(point) {
            return (0, false);
        }
        if !self.pcg_v2 {
            return (
                self.sample(point)
                    .map_or(0, |s| i32::from(s.elevation_m) * 100),
                false,
            );
        }
        let (mut h, mut cliff_possible) = if self.geology_v3 {
            (geology::raw_dem_geology_v3_cm(self.seed, point), true)
        } else if self.macro_v2 {
            (raw_dem_macro_v2_cm(self.seed, point), true)
        } else {
            raw_dem_cm_cliff_hint(self.seed, point)
        };
        if !cliff_possible {
            let bx = (point.x - REGION_MIN_X).rem_euclid(INDEX_CELL);
            let by = (point.y - REGION_MIN_Y).rem_euclid(INDEX_CELL);
            if !(4..INDEX_CELL - 4).contains(&bx) || !(4..INDEX_CELL - 4).contains(&by) {
                cliff_possible = true;
            }
        }
        // Sculpt smooth inland lakes/kettles.
        let bin = self.bin(point);
        if !bin.inland_bodies.is_empty() {
            cliff_possible = true;
            for &idx in &bin.inland_bodies {
                let body = &self.inland_bodies[idx];
                h = body.bed_or_bank_cm(point, h);
            }
        }
        // Sculpt smooth river valley incision without any 43 m floodplain cliff.
        for &idx in &bin.rivers {
            let reach = &self.river_reaches_v2[idx];
            let hw = reach.segment.half_width_metres();
            let valley_half = (hw + reach.floodplain_margin_m.min(180)).max(16);
            let pad = valley_half + 4;
            if point.x < reach.segment.from.x.min(reach.segment.to.x) - pad
                || point.x > reach.segment.from.x.max(reach.segment.to.x) + pad
                || point.y < reach.segment.from.y.min(reach.segment.to.y) - pad
                || point.y > reach.segment.from.y.max(reach.segment.to.y) + pad
            {
                continue;
            }
            cliff_possible = true;
            if point.x < reach.segment.from.x.min(reach.segment.to.x) - valley_half
                || point.x > reach.segment.from.x.max(reach.segment.to.x) + valley_half
                || point.y < reach.segment.from.y.min(reach.segment.to.y) - valley_half
                || point.y > reach.segment.from.y.max(reach.segment.to.y) + valley_half
            {
                continue;
            }
            if let Some((dist, t)) =
                segment_distance_and_t(point, reach.segment.from, reach.segment.to)
                && dist <= valley_half
            {
                let raw_stage = (f64::from(reach.start_stage_cm)
                    + f64::from(reach.end_stage_cm - reach.start_stage_cm) * t)
                    .round() as i32;
                let stage_cm = if self.macro_v2 {
                    (raw_stage + 11_200).clamp(h.saturating_sub(1_150), h)
                } else {
                    raw_stage
                };
                if dist <= hw {
                    h = h.min(stage_cm.saturating_sub(60).max(0));
                } else {
                    let frac = f64::from(dist - hw) / f64::from((valley_half - hw).max(1));
                    let smooth = frac * frac * (3.0 - 2.0 * frac);
                    let incised =
                        (f64::from(stage_cm) + f64::from(h - stage_cm) * smooth).round() as i32;
                    h = h.min(incised);
                }
            }
        }
        if let Some(lake) = self.lakes.first() {
            let shore_dist = lake.shore_distance(point);
            let pool_cm = i32::from(lake.surface_elevation_m) * 100;
            if lake.contains(point) {
                return (pool_cm.saturating_sub(150).max(0), true);
            }
            if shore_dist < 264 {
                cliff_possible = true;
            }
            if shore_dist < 256 {
                let t = f64::from(shore_dist) / 256.0;
                let smooth = t * t * (3.0 - 2.0 * t);
                let shore_cm = pool_cm + 80;
                h = (f64::from(shore_cm) + f64::from(h - shore_cm) * smooth).round() as i32;
            }
        }
        (h.clamp(0, self.dem_max_cm()), cliff_possible)
    }

    /// Terrain slope magnitude in permille (`Δcm / 100cm * 1000 / span`).
    pub fn terrain_slope_permille(&self, point: Point) -> u16 {
        if !Self::contains(point) {
            return 0;
        }
        let step = 4;
        let hw = self.base_height_cm(Point::new(point.x - step, point.y));
        let he = self.base_height_cm(Point::new(point.x + step, point.y));
        let hn = self.base_height_cm(Point::new(point.x, point.y - step));
        let hs = self.base_height_cm(Point::new(point.x, point.y + step));
        let dx = f64::from(he - hw) / (2.0 * f64::from(step) * 100.0);
        let dy = f64::from(hs - hn) / (2.0 * f64::from(step) * 100.0);
        let grad = (dx * dx + dy * dy).sqrt();
        (grad * 1000.0).round().clamp(0.0, 5000.0) as u16
    }

    /// Groundwater table depth below the surface in cm (`<= 0` means surface water/saturated).
    pub fn water_table_depth_cm(&self, point: Point) -> i32 {
        if !Self::contains(point) {
            return 0;
        }
        if !self.pcg_v2 {
            return if self.sample(point).is_some_and(|s| s.water) {
                0
            } else {
                320
            };
        }
        if self.is_lake(point) || self.is_inland_water(point) {
            return 0;
        }
        let bin = self.bin(point);
        let water = self.water_at(point, bin);
        if water == Water::Channel {
            return 0;
        }
        if self
            .inland_bodies
            .iter()
            .any(|b| b.kind == WaterBodyKind::Wetland && b.bank_at(point))
        {
            return 25;
        }
        let surf_cm = self.base_height_cm(point);
        let wt_cm = self
            .hydrology_v2
            .as_ref()
            .map_or(surf_cm - 320, |h| h.water_table_elevation_cm(point));
        let depth = (surf_cm - wt_cm).max(20);
        if water == Water::Floodplain {
            depth.min(180)
        } else {
            depth
        }
    }

    pub fn is_flooded_or_wetland(&self, point: Point) -> bool {
        if !Self::contains(point) {
            return true;
        }
        if !self.pcg_v2 {
            return self.sample(point).is_some_and(|s| s.water);
        }
        self.is_lake(point)
            || self.is_inland_water(point)
            || self.water_at(point, self.bin(point)) == Water::Channel
            || self
                .inland_body_bank_at(point)
                .is_some_and(|b| b.kind == WaterBodyKind::Wetland)
    }

    pub fn inland_water_bodies(&self) -> &[InlandWaterBody] {
        &self.inland_bodies
    }

    pub fn river_reaches_v2(&self) -> &[RiverReachV2] {
        &self.river_reaches_v2
    }

    pub fn runoff_totals(&self) -> Option<(f64, f64)> {
        self.hydrology_v2.as_ref().map(|h| h.runoff_totals())
    }

    pub fn max_strahler_order(&self) -> u8 {
        self.hydrology_v2
            .as_ref()
            .map_or(0, |h| h.max_strahler_order())
    }

    pub fn hydrology_depression_cells(&self) -> usize {
        self.hydrology_v2
            .as_ref()
            .map_or(0, |h| h.depression_count())
    }

    pub fn hydrology_peak_flow(&self) -> f32 {
        self.hydrology_v2
            .as_ref()
            .map_or(0.0, |h| h.peak_flow_accum())
    }

    pub(crate) fn astar_cell_cost_grid(&self) -> (Vec<i32>, Vec<u8>) {
        use rayon::prelude::*;
        let cols = (REGION_WIDTH / 1_500) as usize;
        let rows = (REGION_HEIGHT / 1_500) as usize;
        let row_data: Vec<(Vec<i32>, Vec<u8>)> = (0..rows)
            .into_par_iter()
            .map(|r| {
                let mut h_row = vec![0i32; cols];
                let mut f_row = vec![0u8; cols];
                for c in 0..cols {
                    let pt = Point::new(
                        REGION_MIN_X + c as i32 * 1_500 + 750,
                        REGION_MIN_Y + r as i32 * 1_500 + 750,
                    );
                    h_row[c] = self
                        .hydrology_v2
                        .as_ref()
                        .map_or_else(|| raw_dem_cm(self.seed, pt), |h| h.raw_cm_at(c, r));
                    if self.is_lake(pt) || self.is_inland_water(pt) {
                        f_row[c] = 1;
                    } else if self
                        .hydrology_v2
                        .as_ref()
                        .is_some_and(|h| h.is_channel_cell(c, r))
                    {
                        f_row[c] = 2;
                    }
                }
                (h_row, f_row)
            })
            .collect();
        let count = cols * rows;
        let mut heights = Vec::with_capacity(count);
        let mut flags = Vec::with_capacity(count);
        for (h_row, f_row) in row_data {
            heights.extend_from_slice(&h_row);
            flags.extend_from_slice(&f_row);
        }
        (heights, flags)
    }

    /// A bridge is constrained by the pool stage even when its channel
    /// runs several metres below that datum. Dry controls retain the DEM.
    pub(crate) fn crossing_control_cm(&self, p: Point) -> i32 {
        self.inland_body_at(p).map_or_else(
            || self.base_height_cm(p),
            |body| body.pool_stage_cm.max(self.base_height_cm(p)),
        )
    }

    /// Water-bed ownership without material, climate or settlement sampling.
    pub(crate) fn is_open_water(&self, point: Point) -> bool {
        Self::contains(point)
            && (self.water_at(point, self.bin(point)) == Water::Channel
                || self.is_inland_water(point))
    }

    pub fn is_inland_water(&self, point: Point) -> bool {
        if self.inland_bodies.is_empty() || !Self::contains(point) {
            return false;
        }
        let bin = self.bin(point);
        bin.inland_bodies
            .iter()
            .any(|&idx| self.inland_bodies[idx].contains(point))
    }

    fn inland_body_at(&self, point: Point) -> Option<&InlandWaterBody> {
        if self.inland_bodies.is_empty() || !Self::contains(point) {
            return None;
        }
        let bin = self.bin(point);
        bin.inland_bodies
            .iter()
            .map(|&idx| &self.inland_bodies[idx])
            .find(|b| b.contains(point))
    }

    fn inland_body_bank_at(&self, point: Point) -> Option<&InlandWaterBody> {
        if self.inland_bodies.is_empty() || !Self::contains(point) {
            return None;
        }
        let bin = self.bin(point);
        bin.inland_bodies
            .iter()
            .map(|&idx| &self.inland_bodies[idx])
            .find(|b| b.bank_at(point))
    }

    pub fn settlements(&self) -> &[Settlement] {
        &self.settlements
    }

    pub(crate) fn settlements_in_rect(&self, min: Point, max: Point) -> Vec<Settlement> {
        if max.x < REGION_MIN_X
            || max.y < REGION_MIN_Y
            || min.x >= REGION_MIN_X + REGION_WIDTH
            || min.y >= REGION_MIN_Y + REGION_HEIGHT
        {
            return Vec::new();
        }
        let min_bx = bin_x(min.x);
        let max_bx = bin_x(max.x);
        let min_by = bin_y(min.y);
        let max_by = bin_y(max.y);
        let mut indices = Vec::new();
        for by in min_by..=max_by {
            for bx in min_bx..=max_bx {
                indices.extend_from_slice(&self.bins[bin_number(bx, by)].settlements);
            }
        }
        indices.sort_unstable();
        indices.dedup();
        indices
            .into_iter()
            .map(|index| self.settlements[index])
            .filter(|anchor| {
                let nearest_x = anchor.center.x.clamp(min.x, max.x);
                let nearest_y = anchor.center.y.clamp(min.y, max.y);
                distance_squared(anchor.center, Point::new(nearest_x, nearest_y))
                    <= i64::from(anchor.radius).pow(2)
            })
            .collect()
    }

    pub fn roads(&self) -> &[RoadLink] {
        &self.road_links
    }

    /// The county grid is independent of trunks and town street overlays.
    // Only county roads outside municipal boundaries are carried by the
    // base layer. Stream channels have spans, lakes and reservoirs do not.
    pub(crate) fn county_grade(&self, p: Point) -> bool {
        Self::contains(p)
            && self.settlement_at(p, self.bin(p)).is_none()
            && !self.is_lake(p)
            && !self.is_inland_water(p)
    }

    pub fn county_road(&self, point: Point) -> bool {
        Self::contains(point)
            && !self.is_lake(point)
            && !self.is_inland_water(point)
            && county::covers(self, point)
    }

    /// Nominal grid alignments before coastline clipping in `county_road`.
    pub fn county_segments(&self) -> impl Iterator<Item = CountyRoadSegment> + '_ {
        county::segments(self)
    }

    pub(crate) fn county_segments_in_road_bin(
        &self,
        bin: Point,
    ) -> impl Iterator<Item = CountyRoadSegment> + '_ {
        county::segments_in_road_bin(self, bin)
    }

    pub fn county_segments_in_chunk(&self, coord: crate::ChunkCoord) -> Vec<CountyRoadSegment> {
        county::segments_in_chunk(self, coord)
    }

    /// Centerline inventory before overlay and reuse of shared alignments.
    pub fn county_road_summary(&self) -> CountyRoadSummary {
        self.county_segments()
            .fold(CountyRoadSummary::default(), |mut summary, segment| {
                summary.segments += 1;
                summary.centerline_metres += distance(segment.from, segment.to);
                summary
            })
    }

    pub fn rivers(&self) -> &[RiverSegment] {
        &self.rivers
    }

    pub fn lakes(&self) -> &[Lake] {
        &self.lakes
    }

    pub fn lake_at(&self, point: Point) -> Option<&Lake> {
        self.lakes.iter().find(|lake| lake.contains(point))
    }

    pub fn is_lake(&self, point: Point) -> bool {
        self.lake_at(point).is_some()
    }

    pub(crate) fn coastal_strip_near(&self, point: Point, margin: i32) -> bool {
        self.lakes.iter().any(|lake| lake.coast_near(point, margin))
    }

    pub(crate) fn coastal_bank_metres(&self, point: Point) -> Option<f32> {
        if !Self::contains(point) {
            return None;
        }
        self.lakes
            .iter()
            .filter(|lake| lake.coast_near(point, 1))
            .find_map(|lake| lake.bank_relief(point, elevation(self.seed, point, false)))
    }

    pub fn shore_sites(&self) -> Vec<ShoreSite> {
        self.lakes
            .iter()
            .flat_map(Lake::shore_sites)
            .filter(|site| self.sample(site.dry).is_some_and(|sample| !sample.water))
            .collect()
    }

    pub fn summary(&self) -> RegionSummary {
        let settlement_count = |kind| self.settlements.iter().filter(|s| s.kind == kind).count();
        RegionSummary {
            area_km2: REGION_AREA_KM2,
            metros: settlement_count(SettlementKind::Metro),
            regional_centers: settlement_count(SettlementKind::Regional),
            towns: settlement_count(SettlementKind::Town),
            villages: settlement_count(SettlementKind::Village),
            road_links: self.road_links.len(),
            road_metres: self
                .road_segments
                .iter()
                .map(|&(a, b, _)| distance(a, b))
                .sum(),
            river_segments: self.rivers.len(),
            river_metres: self.rivers.iter().map(|r| distance(r.from, r.to)).sum(),
        }
    }

    pub fn sample(&self, point: Point) -> Option<RegionSample> {
        if !Self::contains(point) {
            return None;
        }
        if let Some(lake) = self.lake_at(point) {
            return Some(RegionSample {
                terrain: Terrain::Water,
                land_use: LandUse::Water,
                settlement: None,
                road: None,
                water: true,
                elevation_m: lake.surface_elevation_m,
            });
        }
        if let Some(body) = self.inland_body_at(point) {
            return Some(RegionSample {
                terrain: Terrain::Water,
                land_use: LandUse::Water,
                settlement: None,
                road: None,
                water: true,
                elevation_m: (body.pool_stage_cm / 100).max(0) as u16,
            });
        }
        let bin = self.bin(point);
        let settlement = self.settlement_at(point, bin);
        let road = bin
            .roads
            .iter()
            .filter_map(|&index| {
                let (from, to, class) = self.road_segments[index];
                in_corridor(point, from, to, class.half_width_metres()).then_some(class)
            })
            .max();
        let (water, reach) = self.water_reach_at(point, bin);

        if self.pcg_v2 {
            let (elev_cm, cliff_possible) = self.base_height_cm_with_cliff_hint(point);
            let elevation_m = (elev_cm / 100).max(0) as u16;
            let climate_sample = self.climate_grid().sample(point);
            let land_use = if water == Water::Channel {
                LandUse::Water
            } else if let Some(settlement) = settlement
                && (!self.macro_v2
                    || distance_squared(point, settlement.center)
                        <= i64::from(warped_settlement_radius_m(self.seed, settlement, point))
                            .pow(2))
            {
                settlement_land_macro(self.seed, self.macro_v2, point, settlement)
            } else if self.lakes.iter().any(|lake| lake.bank_at(point))
                || self.inland_body_bank_at(point).is_some()
            {
                LandUse::Wetland
            } else if self.geology_v3 {
                match geology::sample_geology(self.seed, point).biome {
                    geology::WhittakerBiome::AlpineGlacier => LandUse::Pasture,
                    geology::WhittakerBiome::SubalpineConifer
                    | geology::WhittakerBiome::MontanePine
                    | geology::WhittakerBiome::TemperateBroadleaf => LandUse::Woodland,
                    geology::WhittakerBiome::RiparianBottomland
                    | geology::WhittakerBiome::CoastalHeath => LandUse::Wetland,
                    geology::WhittakerBiome::SandDesert
                    | geology::WhittakerBiome::RedrockBadlands => LandUse::Wetland,
                    geology::WhittakerBiome::AridSteppe
                    | geology::WhittakerBiome::PrairieSavanna => LandUse::Pasture,
                }
            } else if self.macro_v2 {
                countryside_macro_v2(self.seed, point, elevation_m, water, &climate_sample)
            } else {
                countryside_with_climate(self.seed, point, elevation_m, water, &climate_sample)
            };
            let cliff_min_cm = if self.geology_v3 {
                26_000
            } else if self.macro_v2 {
                19_000
            } else {
                3_800
            };
            let terrain = if road.is_some() {
                Terrain::Road
            } else if self.geology_v3 && water == Water::Dry && settlement.is_none() {
                let g = geology::sample_geology(self.seed, point);
                if elev_cm > cliff_min_cm
                    && cliff_possible
                    && self.terrain_slope_permille(point) >= ROCK_CLIFF_SLOPE_PERMILLE
                {
                    Terrain::Rock
                } else if matches!(
                    g.biome,
                    geology::WhittakerBiome::AlpineGlacier
                        | geology::WhittakerBiome::RedrockBadlands
                        | geology::WhittakerBiome::SandDesert
                ) {
                    Terrain::Sand
                } else {
                    match land_use {
                        LandUse::Water => Terrain::Water,
                        LandUse::Woodland => Terrain::Forest,
                        LandUse::Wetland => Terrain::Sand,
                        _ => Terrain::Grass,
                    }
                }
            } else if water == Water::Dry
                && settlement.is_none()
                && elev_cm > cliff_min_cm
                && cliff_possible
                && self.terrain_slope_permille(point) >= ROCK_CLIFF_SLOPE_PERMILLE
            {
                Terrain::Rock
            } else {
                match land_use {
                    LandUse::Water => Terrain::Water,
                    LandUse::Woodland => Terrain::Forest,
                    LandUse::Wetland => Terrain::Sand,
                    _ => Terrain::Grass,
                }
            };
            return Some(RegionSample {
                terrain,
                land_use,
                settlement,
                road,
                water: water == Water::Channel,
                elevation_m,
            });
        }

        let base_elevation = elevation(self.seed, point, water != Water::Dry);
        let elevation_m = self
            .lake_drainage
            .as_ref()
            .map_or(base_elevation, |drainage| {
                let connected = reach.is_some_and(|index| drainage.connects(index));
                if water == Water::Channel {
                    return if connected {
                        drainage.stage(point.y)
                    } else {
                        base_elevation
                    };
                }
                let bank = if connected && drainage.adjusts(point.y) {
                    drainage.stage(point.y) + 1
                } else {
                    base_elevation
                };
                self.lakes[0].grade_shore(point, bank)
            });
        let land_use = if water == Water::Channel {
            LandUse::Water
        } else if let Some(settlement) = settlement {
            settlement_land(point, settlement)
        } else if self.lakes.iter().any(|lake| lake.bank_at(point)) {
            LandUse::Wetland
        } else {
            countryside(self.seed, point, base_elevation, water)
        };
        let terrain = if road.is_some() {
            Terrain::Road
        } else {
            match land_use {
                LandUse::Water => Terrain::Water,
                LandUse::Woodland => Terrain::Forest,
                LandUse::Wetland => Terrain::Sand,
                _ => Terrain::Grass,
            }
        };
        Some(RegionSample {
            terrain,
            land_use,
            settlement,
            road,
            water: water == Water::Channel,
            elevation_m,
        })
    }

    fn bin(&self, point: Point) -> &Bin {
        &self.bins[bin_number(bin_x(point.x), bin_y(point.y))]
    }

    /// Dry terrain outside river floodplains and lake banks, even in settlements.
    pub fn is_dry_ground(&self, point: Point) -> bool {
        Self::contains(point)
            && self.lake_at(point).is_none()
            && !self.is_inland_water(point)
            && !self.lakes.iter().any(|lake| lake.bank_at(point))
            && self.inland_body_bank_at(point).is_none()
            && self.water_at(point, self.bin(point)) == Water::Dry
    }

    /// Fast bit-exact pasture/cropland elevation check (equivalent to `sample(p)` + dry/road/settlement
    /// filters without evaluating `terrain_slope_permille`). Used heavily during airfield siting.
    pub(crate) fn sample_pasture_elevation(&self, point: Point) -> Option<u16> {
        if !Self::contains(point)
            || self.lake_at(point).is_some()
            || self.is_inland_water(point)
            || self.lakes.iter().any(|lake| lake.bank_at(point))
            || self.inland_body_bank_at(point).is_some()
        {
            return None;
        }
        let bin = self.bin(point);
        if self.settlement_at(point, bin).is_some() || self.water_at(point, bin) != Water::Dry {
            return None;
        }
        if bin.roads.iter().any(|&index| {
            let (from, to, class) = self.road_segments[index];
            in_corridor(point, from, to, class.half_width_metres())
        }) {
            return None;
        }
        if county::covers(self, point) {
            return None;
        }
        if self.pcg_v2 {
            let elev_cm = self.base_height_cm(point);
            let elevation_m = (elev_cm / 100).max(0) as u16;
            let climate_sample = self.climate_grid().sample(point);
            let land_use = if self.geology_v3 {
                match geology::sample_geology(self.seed, point).biome {
                    geology::WhittakerBiome::AlpineGlacier
                    | geology::WhittakerBiome::AridSteppe
                    | geology::WhittakerBiome::PrairieSavanna => LandUse::Pasture,
                    _ => return None,
                }
            } else if self.macro_v2 {
                countryside_macro_v2(self.seed, point, elevation_m, Water::Dry, &climate_sample)
            } else {
                countryside_with_climate(self.seed, point, elevation_m, Water::Dry, &climate_sample)
            };
            return matches!(land_use, LandUse::Cropland | LandUse::Pasture).then_some(elevation_m);
        }
        let base_elevation = elevation(self.seed, point, false);
        let land_use = countryside(self.seed, point, base_elevation, Water::Dry);
        if !matches!(land_use, LandUse::Cropland | LandUse::Pasture) {
            return None;
        }
        let elevation_m = self.lake_drainage.as_ref().map_or(base_elevation, |_| {
            self.lakes[0].grade_shore(point, base_elevation)
        });
        Some(elevation_m)
    }

    pub(crate) fn is_unsettled_dry_ground(&self, point: Point) -> bool {
        self.is_dry_ground(point) && self.settlement_at(point, self.bin(point)).is_none()
    }

    fn settlement_at(&self, point: Point, bin: &Bin) -> Option<Settlement> {
        bin.settlements
            .iter()
            .filter_map(|&index| {
                let settlement = self.settlements[index];
                let distance = distance_squared(point, settlement.center);
                (distance <= i64::from(settlement.radius).pow(2)).then_some((distance, settlement))
            })
            .min_by_key(|&(distance, settlement)| (distance, settlement.id))
            .map(|(_, site)| site)
    }

    fn water_at(&self, point: Point, bin: &Bin) -> Water {
        self.water_reach_at(point, bin).0
    }

    fn water_reach_at(&self, point: Point, bin: &Bin) -> (Water, Option<usize>) {
        let mut floodplain = None;
        for &index in &bin.rivers {
            let river = self.rivers[index];
            let half_width = river.half_width_metres();
            if in_corridor(point, river.from, river.to, half_width) {
                return (Water::Channel, Some(index));
            }
            let margin = self
                .river_reaches_v2
                .get(index)
                .map_or(hydrology::FLOOD_MARGIN, |r| r.floodplain_margin_m);
            if floodplain.is_none() && in_corridor(point, river.from, river.to, half_width + margin)
            {
                floodplain = Some(index);
            }
        }
        if floodplain.is_some() {
            (Water::Floodplain, floodplain)
        } else if self.geology_v3 {
            match geology::canyon_water_class(self.seed, point) {
                2 => (Water::Channel, None),
                1 => (Water::Floodplain, None),
                _ => (Water::Dry, None),
            }
        } else {
            (Water::Dry, None)
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Water {
    Dry,
    Floodplain,
    Channel,
}

fn elevation(seed: u64, point: Point, floodplain: bool) -> u16 {
    let latitude = (point.y - REGION_MIN_Y) / 8_000;
    let channel_bed = i32::from(hydrology::channel_stage(point.y));
    if floodplain {
        return channel_bed as u16;
    }
    let glacial = (noise(seed, RELIEF, point, 47_000) - 128) / 3;
    let ridges = (noise(seed, RIDGELINE, point, 11_000) - 128) * (2 + latitude / 28) / 17;
    (channel_bed + 43 + glacial + ridges).max(0) as u16
}

/// Smooth continuous multi-scale DEM in centimetres (`0..=12_000` cm = 0–120 m) with
/// Shawnee Hills escarpment relief in the south and glacial moraine basins in the north.
pub(crate) fn raw_dem_cm(seed: u64, point: Point) -> i32 {
    raw_dem_cm_cliff_hint(seed, point).0
}

#[inline]
fn raw_dem_cm_cliff_hint(seed: u64, point: Point) -> (i32, bool) {
    let lat_norm = (f64::from(point.y - REGION_MIN_Y) / f64::from(REGION_HEIGHT)).clamp(0.0, 1.0);
    // Smooth tectonic base: 18 m .. 48 m
    let macro_n = smooth_noise_01(seed, DEM_TILT, point, 48_000);
    let base_m = 18.0 + macro_n * 28.0 + lat_norm * 10.0;

    // Shawnee Hills escarpment & ridged uplands (strongest in southern half, y > 0, reaching ~120 m)
    let ridge_raw = smooth_noise_01(seed, DEM_SHAWNEE, point, 9_500);
    let ridged = 1.0 - (2.0 * ridge_raw - 1.0).abs();
    let ridge_sq = ridged * ridged;
    let shawnee_amp = 16.0 + 46.0 * (lat_norm * lat_norm);
    let shawnee_m = ridge_sq * shawnee_amp;

    // Medium glacial moraine undulation (2.2 km) + fine micro-relief (320 m)
    let glacial_n = smooth_noise_01(seed, DEM_GLACIAL, point, 2_200) - 0.5;
    let detail_n = smooth_noise_01(seed, DEM_DETAIL, point, 320) - 0.5;
    // Escarpment cliff faces along Shawnee ridge flanks (exposes Terrain::Rock on steep slopes).
    let cliff_mask = ((ridge_sq - 0.30) / 0.35).clamp(0.0, 1.0);
    let cliff_m = if cliff_mask > 0.0 {
        let bluff_n = smooth_noise_01(seed, DEM_DETAIL ^ 0x7711, point, 96) - 0.5;
        cliff_mask * (bluff_n * 6.5).tanh() * 9.5
    } else {
        0.0
    };
    let total_m = base_m + shawnee_m + glacial_n * 14.0 + detail_n * 4.0 + cliff_m;
    (
        (total_m * 100.0).round().clamp(0.0, 12_000.0) as i32,
        ridge_sq > 0.24,
    )
}

/// Calmer `v8e` (`macro_atlas_v2`) glacial till-plain DEM (`0..=34_000` cm = 0–340 m):
/// suppresses isotropic crinkled mid-frequency wobble on gentle northern/central plains while
/// raising directional southern Shawnee ridge escarpments smoothly to `~255–315 m`.
pub(crate) fn raw_dem_macro_v2_cm(seed: u64, point: Point) -> i32 {
    let lat_norm = (f64::from(point.y - REGION_MIN_Y) / f64::from(REGION_HEIGHT)).clamp(0.0, 1.0);
    let macro_n = smooth_noise_01(seed, DEM_TILT, point, 64_000);
    let swell_n = smooth_noise_01(seed, DEM_TILT ^ 0x4201, point, 26_000) - 0.5;
    let base_m = 132.0 + macro_n * 30.0 + swell_n * 11.0 + lat_norm * 16.0;

    // Southern Shawnee Hills escarpment (anisotropic WSW-ENE strike, surging cleanly past 250 m).
    let strike_pt = Point::new(point.x / 2 + point.y / 6, point.y - point.x / 5);
    let south_mask = ((lat_norm - 0.52) / 0.44).clamp(0.0, 1.0);
    let south_curve = south_mask * south_mask * (3.0 - 2.0 * south_mask);
    let ridge_raw = smooth_noise_01(seed, DEM_SHAWNEE, strike_pt, 14_500);
    let ridge_sub = smooth_noise_01(seed, DEM_SHAWNEE ^ 0x2088, strike_pt, 6_800);
    let ridged = 1.0 - (2.0 * ridge_raw - 1.0).abs();
    let ridged_sub = 1.0 - (2.0 * ridge_sub - 1.0).abs();
    let shawnee_m = (ridged * ridged * 102.0 + ridged_sub * ridged_sub * 32.0) * south_curve;

    // Gentle attenuated glacial undulation on flat till plains (~0.25x legacy isotropic wobble).
    let relief_gain = 0.24 + 0.65 * south_curve;
    let glacial_n = smooth_noise_01(seed, DEM_GLACIAL, point, 4_800) - 0.5;
    let detail_n = smooth_noise_01(seed, DEM_DETAIL, point, 640) - 0.5;
    let total_m =
        base_m + shawnee_m + glacial_n * (12.0 * relief_gain) + detail_n * (3.2 * relief_gain);
    (total_m * 100.0).round().clamp(0.0, 34_000.0) as i32
}

fn countryside_macro_v2(
    seed: u64,
    point: Point,
    elevation_m: u16,
    water: Water,
    c: &ClimateSample,
) -> LandUse {
    let cover = noise(seed, FIELD, point, 3_600);
    let moist = i32::from(c.moisture);
    let temp = i32::from(c.temperature);
    let lat_norm = (f64::from(point.y - REGION_MIN_Y) / f64::from(REGION_HEIGHT)).clamp(0.0, 1.0);
    // Broad river floodplain terraces recover ~1.5-2.8% wetland share.
    if water == Water::Floodplain && (moist > 340 || cover > 118) {
        LandUse::Wetland
    } else if (elevation_m > 192 && cover > 84)
        || (lat_norm > 0.66 && cover > 112)
        || moist + (1000 - temp) / 3 + cover * 2 > 1_140
    {
        LandUse::Woodland
    } else if cover < 68 || moist < 365 {
        LandUse::Pasture
    } else {
        LandUse::Cropland
    }
}

/// Continuous quintic-interpolated value noise in `[0.0, 1.0]`.
fn smooth_noise_01(seed: u64, salt: u64, point: Point, scale: i32) -> f64 {
    let scale = scale.max(1);
    let gx = point.x.div_euclid(scale);
    let gy = point.y.div_euclid(scale);
    let fx = f64::from(point.x.rem_euclid(scale)) / f64::from(scale);
    let fy = f64::from(point.y.rem_euclid(scale)) / f64::from(scale);
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let ux = fade(fx);
    let uy = fade(fy);
    let v = |cx: i32, cy: i32| -> f64 { (sample(seed, salt, cx, cy) & 0xffff) as f64 / 65535.0 };
    let a = v(gx, gy);
    let b = v(gx + 1, gy);
    let c = v(gx, gy + 1);
    let d = v(gx + 1, gy + 1);
    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    top + (bot - top) * uy
}

fn segment_distance_and_t(point: Point, from: Point, to: Point) -> Option<(i32, f64)> {
    let dx = f64::from(to.x - from.x);
    let dy = f64::from(to.y - from.y);
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1.0 {
        return Some((distance(point, from) as i32, 0.0));
    }
    let px = f64::from(point.x - from.x);
    let py = f64::from(point.y - from.y);
    let t = ((px * dx + py * dy) / len_sq).clamp(0.0, 1.0);
    let cx = f64::from(from.x) + dx * t;
    let cy = f64::from(from.y) + dy * t;
    let dist = ((f64::from(point.x) - cx).hypot(f64::from(point.y) - cy)).round() as i32;
    Some((dist, t))
}

/// Smooth angularly and noise-warped effective sprawl radius strictly inside `[0.50, 1.00]`
/// of `settlement.radius` for `macro_atlas_v2`, replacing compass-circle halos on `Z2`/`Z3`
/// without spilling past the settlement spatial-bin indexing radius.
pub fn warped_settlement_radius_m(seed: u64, settlement: Settlement, point: Point) -> i32 {
    if settlement.radius <= 600 {
        return settlement.radius;
    }
    let dx = f64::from(point.x - settlement.center.x);
    let dy = f64::from(point.y - settlement.center.y);
    let ang = dy.atan2(dx);
    let h = sample(seed, 0x5572_6261_u64, settlement.id as i32, 17);
    let p1 = ((h & 0xffff) as f64 / 65_535.0) * std::f64::consts::TAU;
    let p2 = (((h >> 16) & 0xffff) as f64 / 65_535.0) * std::f64::consts::TAU;
    let p3 = (((h >> 32) & 0xffff) as f64 / 65_535.0) * std::f64::consts::TAU;
    let lobes = 0.14 * (2.0 * ang + p1).sin()
        + 0.10 * (3.0 * ang + p2).sin()
        + 0.05 * (5.0 * ang + p3).sin();
    let n_scale = (settlement.radius / 3).clamp(1_200, 4_200);
    let n = f64::from(noise(seed, 0x5572_6262_u64, point, n_scale)) / 255.0 - 0.5;
    let factor = (0.78 + lobes + n * 0.24).clamp(0.50, 1.0);
    (f64::from(settlement.radius) * factor).round() as i32
}

fn settlement_land_macro(
    seed: u64,
    macro_v2: bool,
    point: Point,
    settlement: Settlement,
) -> LandUse {
    if !macro_v2 {
        return settlement_land(point, settlement);
    }
    let eff = warped_settlement_radius_m(seed, settlement, point);
    let core = match settlement.kind {
        SettlementKind::Metro => eff / 3,
        SettlementKind::Regional => eff / 4,
        SettlementKind::Town => return LandUse::Town,
        SettlementKind::Village => return LandUse::Village,
    };
    if distance_squared(point, settlement.center) <= i64::from(core).pow(2) {
        LandUse::Urban
    } else {
        LandUse::Suburban
    }
}

fn settlement_land(point: Point, settlement: Settlement) -> LandUse {
    let core = match settlement.kind {
        SettlementKind::Metro => settlement.radius / 3,
        SettlementKind::Regional => settlement.radius / 4,
        SettlementKind::Town => return LandUse::Town,
        SettlementKind::Village => return LandUse::Village,
    };
    if distance_squared(point, settlement.center) <= i64::from(core).pow(2) {
        LandUse::Urban
    } else {
        LandUse::Suburban
    }
}

fn countryside(seed: u64, point: Point, elevation_m: u16, water: Water) -> LandUse {
    let moisture = noise(seed, MOISTURE, point, MOISTURE_SCALE);
    let cover = noise(seed, FIELD, point, 2_400);
    let south = (point.y - REGION_MIN_Y) / 24_000;
    let woodland_threshold = 532 - south;
    if water == Water::Floodplain && moisture > 106 {
        LandUse::Wetland
    } else if moisture * 2 + cover > woodland_threshold || (elevation_m > 240 && cover > 135) {
        LandUse::Woodland
    } else if cover < 68 || moisture < 43 {
        LandUse::Pasture
    } else {
        LandUse::Cropland
    }
}

fn countryside_with_climate(
    seed: u64,
    point: Point,
    elevation_m: u16,
    water: Water,
    c: &ClimateSample,
) -> LandUse {
    let cover = noise(seed, FIELD, point, 2_400);
    let moist = i32::from(c.moisture);
    let temp = i32::from(c.temperature);
    if water == Water::Floodplain && moist > 560 {
        LandUse::Wetland
    } else if moist + (1000 - temp) / 3 + cover * 2 > 1_120 || (elevation_m > 68 && cover > 95) {
        LandUse::Woodland
    } else if cover < 64 || moist < 360 {
        LandUse::Pasture
    } else {
        LandUse::Cropland
    }
}

fn bins_between(from: Point, to: Point, margin: i32) -> impl Iterator<Item = usize> {
    let min_x = bin_x(from.x.min(to.x) - margin);
    let max_x = bin_x(from.x.max(to.x) + margin);
    let min_y = bin_y(from.y.min(to.y) - margin);
    let max_y = bin_y(from.y.max(to.y) + margin);
    (min_y..=max_y).flat_map(move |y| (min_x..=max_x).map(move |x| bin_number(x, y)))
}

fn bin_x(x: i32) -> i32 {
    ((x - REGION_MIN_X).div_euclid(INDEX_CELL)).clamp(0, INDEX_COLUMNS - 1)
}

fn bin_y(y: i32) -> i32 {
    ((y - REGION_MIN_Y).div_euclid(INDEX_CELL)).clamp(0, INDEX_ROWS - 1)
}

fn bin_number(x: i32, y: i32) -> usize {
    (y * INDEX_COLUMNS + x) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_array_and_decode_binary_reject_truncated_inputs_without_panicking() {
        let mut short: &[u8] = &[1, 2];
        assert!(read_array::<4>(&mut short, "test").is_err());

        let mut buf: &[u8] = &[1, 2, 3, 4, 5];
        assert_eq!(read_array::<4>(&mut buf, "test"), Ok([1, 2, 3, 4]));
        assert_eq!(buf, &[5]);

        assert!(RegionAtlas::decode_binary(&[], 42, false, false).is_err());
        assert!(RegionAtlas::decode_binary(&[1, 0, 0, 0], 42, false, false).is_err());
    }

    #[test]
    fn concurrent_same_seed_atlas_cache_writes_never_collide() {
        let atlas = RegionAtlas::new(42);
        let dir = std::env::temp_dir().join(format!("sl_d14_race_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        let target = dir.join("atlas-42-v300.bin");

        std::thread::scope(|scope| {
            for _ in 0..4 {
                let atlas_ref = &atlas;
                let path_ref = &target;
                scope.spawn(move || {
                    for _ in 0..3 {
                        atlas_ref
                            .save_cached(path_ref, 300, 3)
                            .expect("concurrent save_cached must never collide with os error 2");
                    }
                });
            }
        });

        assert!(target.is_file(), "published atlas cache file must exist");
        let leftover_tmps = fs::read_dir(&dir)
            .expect("read temp dir")
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
            .count();
        assert_eq!(leftover_tmps, 0, "no orphan .tmp files may remain");
        let loaded =
            RegionAtlas::try_load_cached(&target, 42, 300, 3).expect("reloaded cache must verify");
        assert_eq!(loaded.settlements().len(), atlas.settlements().len());
        let _ = fs::remove_dir_all(&dir);
    }
}
