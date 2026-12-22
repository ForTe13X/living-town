//! `v33` Real-Time Bevy `0.20.1` CinemaScope (`2.39:1`) Look-Dev & Continuous `Plan-Séquence`
//! Catmull-Rom 3D Camera Rail Plugin (`Reports 48–49` & Phase 22 Long-Take Translation).
//!
//! Brings Epic Fab / theatrical feature-cinema polish live into `sandbox.exe` without touching
//! default orthographic or standard ArchViz modes:
//! - **`--cinema-scope` / `F4` Live Toggle:**
//!   1. Frames an exact **`2.39:1` CinemaScope** theatrical aperture (`16.5%` top & bottom obsidian
//!      mattes inside `1440×900` = `1440×603`) so oblique `3/4` architectural vistas read like film.
//!   2. Applies Report 48/49 optical **halation `Bloom::NATURAL`** (`intensity: 0.23`, wide low-freq
//!      glow around 34 Edison marquee bulbs, streetlamps & dawn highlights) + punchy **`AgX`**
//!      filmic `ColorGrading` (`post_saturation: 1.12`, rich deep shadows).
//!   3. Automatically switches `--visit rue-de-seine` and `--visit nuclear-twin` to Report 48's
//!      oblique human eye-level `3/4` framing (unless explicit `--camera-yaw` is supplied).
//! - **`--cinema-rail [secs]`:**
//!   Drives a smooth, unbroken, zero-cut **Catmull-Rom 3D Steadicam / Technocrane `Plan-Séquence`**
//!   trajectory directly across multiple lighting & architectural zones (100% deterministic under
//!   `--capture-fixed`!), e.g.:
//!   - `RueDeSeineBlock`: low wet `2K` cobblestones -> backlit *Les Quatre Cents Coups* & 34 Edison
//!     bulbs -> smooth doorway threshold approach to `L3` Konbini -> slow crane reveal of the 1859
//!     Haussmann parallax facade & receding boulevard!
//!   - `NuclearTwin`: foreground bolted stainless main-steam pipes, safety-yellow catwalk & red
//!     gate valves over patchy wet apron -> sweeping Technocrane rise revealing both `2K` formwork
//!     concrete Shield Domes & 145 m Hyperboloid Cooling Towers at golden dawn!
#![warn(clippy::unwrap_used)]

use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

use bevy::{
    camera::Exposure,
    post_process::{
        bloom::Bloom,
        dof::{DepthOfField, DepthOfFieldMode},
    },
    prelude::*,
    render::view::ColorGrading,
};

use crate::assembly_view::proc_interior::ProcInteriorPreset;
use crate::lighting_cycle::CircadianLightingState;
use crate::{Expedition, SimSet, ground};

#[derive(Resource, Default, Clone, Debug)]
pub struct CinemaScopeLaunch {
    pub enabled: bool,
    pub rail_duration_s: Option<f32>,
    pub cinema_35mm: bool,
    pub film_spec: Option<PathBuf>,
}

#[derive(Resource, Clone, Debug)]
pub struct CinemaScopeState {
    pub enabled: bool,
    pub rail_active: bool,
    pub rail_duration_s: f32,
    pub rail_elapsed_s: f32,
    pub dirty: bool,
    pub cinema_35mm: bool,
    pub focus_locked: bool,
    pub locked_focus_distance_m: f32,
    pub film_spec_path: Option<PathBuf>,
    pub film_spec_mtime: Option<SystemTime>,
    pub film_spec: Option<crate::lisp_film::FilmSpec>,
    pub film_elapsed_s: f32,
}

impl Default for CinemaScopeState {
    fn default() -> Self {
        Self {
            enabled: false,
            rail_active: false,
            rail_duration_s: 12.0,
            rail_elapsed_s: 0.0,
            dirty: true,
            cinema_35mm: false,
            focus_locked: false,
            locked_focus_distance_m: 6.5,
            film_spec_path: None,
            film_spec_mtime: None,
            film_spec: None,
            film_elapsed_s: 0.0,
        }
    }
}

#[derive(Component)]
struct CinemaLetterboxBar;

/// One 3D keyframe (`eye`, `look_at`, `fov_deg`) along a continuous Catmull-Rom `Plan-Séquence`.
#[derive(Clone, Copy, Debug)]
pub struct RailKeyframe {
    pub eye: Vec3,
    pub target: Vec3,
    pub fov_deg: f32,
}

/// Evaluate a smooth centripetal-style uniform Catmull-Rom spline over `keys` at `u in [0, 1]`.
pub fn eval_catmull_rom_vec3(pts: &[Vec3], u: f32) -> Vec3 {
    let n = pts.len();
    if n == 0 {
        return Vec3::ZERO;
    }
    if n == 1 {
        return pts[0];
    }
    let scaled = u.clamp(0.0, 1.0) * (n - 1) as f32;
    let seg = (scaled.floor() as usize).min(n - 2);
    let t = scaled - seg as f32;

    let p0 = pts[seg.saturating_sub(1)];
    let p1 = pts[seg];
    let p2 = pts[(seg + 1).min(n - 1)];
    let p3 = pts[(seg + 2).min(n - 1)];

    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

/// Curated Report 48 / Phase 22 unbroken 3D `Plan-Séquence` keyframes per showcase preset.
pub fn cinema_rail_keyframes(preset: ProcInteriorPreset) -> &'static [RailKeyframe] {
    static PARIS_RAIL: [RailKeyframe; 5] = [
        // 1. Low oblique macro skimming wet 2K cobblestone puddles & cast-iron bollards (unobstructed!)
        RailKeyframe {
            eye: Vec3::new(-11.40, 1.55, 8.60),
            target: Vec3::new(0.80, 2.55, -0.50),
            fov_deg: 50.0,
        },
        // 2. Gliding past BOTH backlit 35mm cinema posters (Truffaut + Varda), 34 Edison bulbs & café candles
        RailKeyframe {
            eye: Vec3::new(-5.40, 1.72, 6.40),
            target: Vec3::new(0.60, 2.35, -0.60),
            fov_deg: 52.0,
        },
        // 3. Intimate approach toward the glazed L3 Konbini doorway & billowing chef apron
        RailKeyframe {
            eye: Vec3::new(-0.35, 1.65, 2.95),
            target: Vec3::new(1.55, 1.55, -3.60),
            fov_deg: 56.0,
        },
        // 4. Sweeping back out past the lit Konbini corner toward Metro Line 2 & Shasen Seigen Machiya
        RailKeyframe {
            eye: Vec3::new(4.80, 2.35, 7.60),
            target: Vec3::new(-1.80, 3.80, -0.80),
            fov_deg: 52.0,
        },
        // 5. Monumental crane reveal across the full wet Parisian boulevard & Haussmann parallax windows
        RailKeyframe {
            eye: Vec3::new(-9.60, 4.40, 11.40),
            target: Vec3::new(2.20, 4.90, -0.80),
            fov_deg: 50.0,
        },
    ];

    static NUCLEAR_RAIL: [RailKeyframe; 5] = [
        // 1. Low oblique catwalk pass looking cleanly OVER safety-yellow rails & crimson valves across wet dawn apron
        RailKeyframe {
            eye: Vec3::new(-9.20, 2.95, 11.40),
            target: Vec3::new(0.80, 4.40, -4.60),
            fov_deg: 52.0,
        },
        // 2. Tracking beside foreground catwalk past bolted west steam rack toward 2K corrugated turbine hall
        RailKeyframe {
            eye: Vec3::new(-4.40, 3.25, 10.60),
            target: Vec3::new(0.20, 4.80, -5.20),
            fov_deg: 54.0,
        },
        // 3. Sweeping past the illuminated 7/7 NRC/ASME sign & sunlit 2K formwork Shield Domes
        RailKeyframe {
            eye: Vec3::new(2.60, 3.65, 10.80),
            target: Vec3::new(-1.40, 5.40, -5.80),
            fov_deg: 54.0,
        },
        // 4. Turning past the 345 kV switchyard gantry, porcelain bushings & sagging catenary cables
        RailKeyframe {
            eye: Vec3::new(9.40, 4.10, 9.80),
            target: Vec3::new(-2.20, 5.20, -4.80),
            fov_deg: 52.0,
        },
        // 5. Technocrane dawn reveal framing both 145 m Hyperboloid Cooling Towers & river intake
        RailKeyframe {
            eye: Vec3::new(-6.80, 6.80, 15.20),
            target: Vec3::new(0.40, 5.20, -5.20),
            fov_deg: 50.0,
        },
    ];

    static ALPINE_RAIL: [RailKeyframe; 4] = [
        RailKeyframe {
            eye: Vec3::new(-9.20, 2.20, 9.40),
            target: Vec3::new(1.20, 4.20, -4.20),
            fov_deg: 56.0,
        },
        RailKeyframe {
            eye: Vec3::new(-5.80, 3.10, 6.20),
            target: Vec3::new(1.80, 4.80, -6.20),
            fov_deg: 58.0,
        },
        RailKeyframe {
            eye: Vec3::new(-1.80, 4.20, 4.80),
            target: Vec3::new(2.20, 5.40, -7.20),
            fov_deg: 56.0,
        },
        RailKeyframe {
            eye: Vec3::new(-6.40, 5.80, 10.40),
            target: Vec3::new(1.40, 5.60, -7.80),
            fov_deg: 54.0,
        },
    ];

    static GLACIAL_RAIL: [RailKeyframe; 5] = [
        // 1. Unobstructed open-shoreline framing of Elena seated inside the furnished Tea Pavilion + kilim rug
        RailKeyframe {
            eye: Vec3::new(-2.20, 2.15, 8.80),
            target: Vec3::new(-4.90, 1.45, 4.55),
            fov_deg: 50.0,
        },
        // 2. Gliding smoothly east past the tarn depth plaque toward Claire walking down the cedar pier
        RailKeyframe {
            eye: Vec3::new(-1.40, 2.25, 6.60),
            target: Vec3::new(0.45, 1.25, 0.90),
            fov_deg: 50.0,
        },
        // 3. Sweeping around the live Archimedean moored rowboat, starboard boarding heel & AVBD mooring rope
        RailKeyframe {
            eye: Vec3::new(3.60, 2.15, 4.90),
            target: Vec3::new(1.30, 0.95, 0.35),
            fov_deg: 48.0,
        },
        // 4. Slow crane rise framing the feathered botanical spruce & golden larch grove beneath Cathedral Peaks
        RailKeyframe {
            eye: Vec3::new(6.20, 3.85, 7.80),
            target: Vec3::new(-0.80, 4.10, -14.0),
            fov_deg: 52.0,
        },
        // 5. Grand open-valley horizon reveal uniting pavilion, pier, boat, forest & 1.08 km layered cirque
        RailKeyframe {
            eye: Vec3::new(-0.60, 4.95, 11.40),
            target: Vec3::new(0.0, 4.40, -18.0),
            fov_deg: 52.0,
        },
    ];

    static CHARACTER_CAST_RAIL: [RailKeyframe; 5] = [
        // 1. Low oblique 3/4 tracking Claire strolling on wet 2K flagstones (v42: +12cm crown headroom!)
        RailKeyframe {
            eye: Vec3::new(-3.35, 1.48, 3.05),
            target: Vec3::new(-1.60, 1.14, 0.22),
            fov_deg: 44.0,
        },
        // 2. Gliding smoothly into editorial portrait close-up past Julien & Elena with full tall-male headroom
        RailKeyframe {
            eye: Vec3::new(-0.65, 1.56, 2.75),
            target: Vec3::new(0.0, 1.32, -0.08),
            fov_deg: 42.0,
        },
        // 3. Continuing past Elena's panoramic gaze & Marcus's leather-briefcase promenade (v42: +12cm headroom!)
        RailKeyframe {
            eye: Vec3::new(2.15, 1.56, 3.10),
            target: Vec3::new(1.55, 1.24, 0.24),
            fov_deg: 44.0,
        },
        // 4. Low boot-grounding & 3-rocker stride reflection sweep across wet Parisian flagstones
        RailKeyframe {
            eye: Vec3::new(2.95, 1.08, 3.75),
            target: Vec3::new(0.0, 1.10, 0.05),
            fov_deg: 45.0,
        },
        // 5. Full 4-archetype editorial courtyard ensemble reveal (proud plaque + continuous leather briefcase!)
        RailKeyframe {
            eye: Vec3::new(0.0, 1.58, 4.95),
            target: Vec3::new(0.0, 1.28, -0.10),
            fov_deg: 44.0,
        },
    ];

    static BEAR_KITCHEN_RAIL: [RailKeyframe; 5] = [
        // 1. Diagonal entry across walnut tasting counter (Elena) toward Copper Expo Pass (Sydney) & Hot Line (Carmy)
        RailKeyframe {
            eye: Vec3::new(3.45, 1.82, 3.15),
            target: Vec3::new(-0.85, 1.28, -2.25),
            fov_deg: 52.0,
        },
        // 2. Intimate glide past Copper Expo Pass & heat-lamped Risotto/Scallop plates toward Carmy's Cast-Iron Skillet
        RailKeyframe {
            eye: Vec3::new(1.65, 1.62, 1.65),
            target: Vec3::new(-0.55, 1.22, -2.40),
            fov_deg: 48.0,
        },
        // 3. North Hot Line close-up: blue gas flames, simmering copper pots, Cast-Iron Skillet & Brigade Chalkboard
        RailKeyframe {
            eye: Vec3::new(-2.25, 1.58, -1.45),
            target: Vec3::new(0.45, 1.26, -2.65),
            fov_deg: 48.0,
        },
        // 4. Sweeping East into Marcus's Carrara Marble Patisserie Lab (Chocolate Cake, Basque Cheesecake & Market Tote)
        RailKeyframe {
            eye: Vec3::new(1.30, 1.68, -1.45),
            target: Vec3::new(3.75, 1.22, -1.15),
            fov_deg: 48.0,
        },
        // 5. Full brigade reveal uniting Hot Line, Copper Expo Pass, Patisserie Lab & Walnut Tasting Counter
        RailKeyframe {
            eye: Vec3::new(3.15, 2.08, 2.95),
            target: Vec3::new(-1.05, 1.24, -0.80),
            fov_deg: 54.0,
        },
    ];

    static LEGEND_SANCTUARY_RAIL: [RailKeyframe; 5] = [
        // 1. Diagonal sanctuary entry framing Eugenie at the Saffron Consomme Table, Eighth Hearth & Viceroy Vault
        RailKeyframe {
            eye: Vec3::new(3.65, 1.92, 3.25),
            target: Vec3::new(-0.65, 1.28, -1.20),
            fov_deg: 54.0,
        },
        // 2. Intimate pass beside Lin-Dodin tending the glowing Meteoric Star-Iron Wok & Copper Consomme Still
        RailKeyframe {
            eye: Vec3::new(-0.45, 1.64, 2.35),
            target: Vec3::new(-0.85, 1.24, -1.65),
            fov_deg: 48.0,
        },
        // 3. Gilded NW Viceroy Spice Vault (9 Extreme-Biome Specimens) & Disciple Marcus carrying Woven Market Tote
        RailKeyframe {
            eye: Vec3::new(-3.05, 1.68, 0.85),
            target: Vec3::new(-2.35, 1.38, -3.55),
            fov_deg: 48.0,
        },
        // 4. Sweeping past NE Legendary Cookware Relic Shrine (Glacier Cleaver, Bamboo Pagoda, Obsidian Mortar)
        RailKeyframe {
            eye: Vec3::new(0.20, 1.68, -0.95),
            target: Vec3::new(2.75, 1.28, -3.55),
            fov_deg: 48.0,
        },
        // 5. Closing golden ensemble uniting Beloved Tasting Table, Eighth Hearth & Bergson/Spinoza Archive Wall
        RailKeyframe {
            eye: Vec3::new(3.80, 1.96, 3.15),
            target: Vec3::new(0.20, 1.24, 0.40),
            fov_deg: 52.0,
        },
    ];

    static BURGER_FRONTIER_RAIL: [RailKeyframe; 5] = [
        // 1. Diagonal bistro arrival across oak dining floor & craft burger table (Elena) toward Smashburger Pass
        RailKeyframe {
            eye: Vec3::new(-3.40, 1.78, 3.30),
            target: Vec3::new(0.45, 1.35, -2.50),
            fov_deg: 54.0,
        },
        // 2. Close glide past blistering cast-iron smashburger griddle (Marcus + Skillet) & menu chalkboard
        RailKeyframe {
            eye: Vec3::new(-0.35, 1.58, -1.25),
            target: Vec3::new(-2.45, 1.28, -3.45),
            fov_deg: 50.0,
        },
        // 3. Sweeping East into the backlit 36-bottle Wine, Stout & Bourbon Cellar Wall (Sommelier Julien + Tote)
        RailKeyframe {
            eye: Vec3::new(0.25, 1.66, -0.95),
            target: Vec3::new(2.75, 1.48, -3.55),
            fov_deg: 50.0,
        },
        // 4. Turning past the East Orchard Fruit & Patisserie Vitrine back toward the cozy dining lounge
        RailKeyframe {
            eye: Vec3::new(3.15, 1.76, 1.65),
            target: Vec3::new(-1.45, 1.18, 0.85),
            fov_deg: 52.0,
        },
        // 5. Warm closing bistro panorama uniting Grill Pass, 36-Bottle Cellar Wall & Seated Craft Burger Dining
        RailKeyframe {
            eye: Vec3::new(2.80, 1.98, 3.25),
            target: Vec3::new(-0.85, 1.32, -1.80),
            fov_deg: 54.0,
        },
    ];

    static VICEROY_VAULT_RAIL: [RailKeyframe; 5] = [
        // 1. Chiaroscuro treasury entrance over checkered ebony-ivory marble floor toward Banquet & Brass Vault
        RailKeyframe {
            eye: Vec3::new(3.85, 1.92, 3.35),
            target: Vec3::new(-0.25, 1.34, -1.40),
            fov_deg: 54.0,
        },
        // 2. Gliding beside the silver-cloche chiaroscuro Grand Banquet Table (Claire) toward open golden vault gate
        RailKeyframe {
            eye: Vec3::new(2.75, 1.68, 1.55),
            target: Vec3::new(-0.15, 1.30, -1.60),
            fov_deg: 48.0,
        },
        // 3. Intimate heist close-up on Lin-Dodin carrying Glowing Brass Lantern before the backlit spice reliquaries
        RailKeyframe {
            eye: Vec3::new(1.65, 1.58, 0.25),
            target: Vec3::new(0.15, 1.24, -1.45),
            fov_deg: 46.0,
        },
        // 4. Sweeping cleanly south of the ajar brass-wheel vault gate toward Disciple Marcus (Market Tote) & Saffron
        RailKeyframe {
            eye: Vec3::new(-0.45, 1.66, 0.05),
            target: Vec3::new(-1.95, 1.32, -2.85),
            fov_deg: 48.0,
        },
        // 5. Dramatic baroque closing reveal framing Imperial Decree plaque, Golden Vault Grille & Candlelit Banquet
        RailKeyframe {
            eye: Vec3::new(-3.35, 1.92, 3.05),
            target: Vec3::new(0.35, 1.35, -0.85),
            fov_deg: 54.0,
        },
    ];

    static GLACIER_CELLAR_RAIL: [RailKeyframe; 5] = [
        // 1. Warm amber oil-lantern nook vs sub-zero glacial cyan vault entrance
        RailKeyframe {
            eye: Vec3::new(3.65, 1.85, 3.20),
            target: Vec3::new(-0.80, 1.25, -1.20),
            fov_deg: 54.0,
        },
        // 2. Close glide onto Lin-Dodin wielding the Glacier Cleaver over the central ice butchery block
        RailKeyframe {
            eye: Vec3::new(1.65, 1.62, 1.95),
            target: Vec3::new(-0.55, 1.22, -0.35),
            fov_deg: 48.0,
        },
        // 3. Sweeping smoothly West toward translucent ice curing shelves & Marcus tending cedar brine barrels
        RailKeyframe {
            eye: Vec3::new(-0.35, 1.66, 1.45),
            target: Vec3::new(-2.45, 1.38, -2.65),
            fov_deg: 48.0,
        },
        // 4. Panning cleanly East across hanging alpine charcuterie rail & crystal glacier harvesting plinth
        RailKeyframe {
            eye: Vec3::new(0.85, 1.72, -0.55),
            target: Vec3::new(2.55, 1.52, -3.25),
            fov_deg: 50.0,
        },
        // 5. Closing glacial chiaroscuro panorama uniting Ice Wall, Butchery Block & Tasting Nook
        RailKeyframe {
            eye: Vec3::new(3.40, 1.92, 2.95),
            target: Vec3::new(-0.45, 1.28, -0.85),
            fov_deg: 54.0,
        },
    ];

    static BASALT_HEARTH_RAIL: [RailKeyframe; 5] = [
        // 1. Arrival over SE geothermal tasting table toward central 96C caldera broth cauldron & copper hood
        RailKeyframe {
            eye: Vec3::new(3.75, 1.88, 3.25),
            target: Vec3::new(-0.45, 1.32, -0.85),
            fov_deg: 54.0,
        },
        // 2. Intimate pass beside Lin-Dodin tending the glowing caldera cauldron with Cast-Iron Skillet
        RailKeyframe {
            eye: Vec3::new(2.55, 1.62, 1.25),
            target: Vec3::new(-0.25, 1.26, -0.45),
            fov_deg: 48.0,
        },
        // 3. Gliding cleanly past the steaming mineral vent toward Marcus harvesting saffron & sea-salt terraces
        RailKeyframe {
            eye: Vec3::new(2.15, 1.72, -1.35),
            target: Vec3::new(-3.45, 1.18, -2.05),
            fov_deg: 50.0,
        },
        // 4. Sweeping cleanly East across open hearth aisle framing volcanic amphorae & crimson ember peppers
        RailKeyframe {
            eye: Vec3::new(0.45, 1.74, -1.85),
            target: Vec3::new(3.05, 1.50, -3.45),
            fov_deg: 50.0,
        },
        // 5. Dramatic closing volcanic chiaroscuro ensemble
        RailKeyframe {
            eye: Vec3::new(3.45, 1.94, 3.10),
            target: Vec3::new(-0.55, 1.30, -0.75),
            fov_deg: 54.0,
        },
    ];

    static ATELIER_EMPORIUM_RAIL: [RailKeyframe; 5] = [
        // 1. Sunlit gallery arrival across Proustian tea & Forma still-life table toward 67M-SKU wall
        RailKeyframe {
            eye: Vec3::new(3.55, 1.88, 3.25),
            target: Vec3::new(-0.45, 1.35, -1.65),
            fov_deg: 54.0,
        },
        // 2. Gliding West past Claire reading toward Cremona Luthier Julien beside the Balzac Press
        RailKeyframe {
            eye: Vec3::new(1.85, 1.64, 2.35),
            target: Vec3::new(-2.95, 1.28, 0.65),
            fov_deg: 48.0,
        },
        // 3. Hero close-up on Julien holding the amber-varnished Luthier Violin (10th KTX2 hand prop!)
        RailKeyframe {
            eye: Vec3::new(-1.15, 1.58, 1.35),
            target: Vec3::new(-3.85, 1.24, 0.55),
            fov_deg: 46.0,
        },
        // 4. Sweeping North-East past backlit 36-SKU Factorized Emporium wall & Curator Marcus
        RailKeyframe {
            eye: Vec3::new(-1.65, 1.68, -1.65),
            target: Vec3::new(0.45, 1.48, -3.65),
            fov_deg: 48.0,
        },
        // 5. Closing museum panorama uniting Press, Luthier Bench, Million-SKU Wall & Tea Table
        RailKeyframe {
            eye: Vec3::new(3.40, 1.92, 3.05),
            target: Vec3::new(-0.35, 1.30, -0.85),
            fov_deg: 54.0,
        },
    ];

    match preset {
        ProcInteriorPreset::RueDeSeineBlock | ProcInteriorPreset::KonbiniInterior => &PARIS_RAIL,
        ProcInteriorPreset::NuclearTwin => &NUCLEAR_RAIL,
        ProcInteriorPreset::GlacialLake => &GLACIAL_RAIL,
        ProcInteriorPreset::CharacterCast => &CHARACTER_CAST_RAIL,
        ProcInteriorPreset::BearKitchen => &BEAR_KITCHEN_RAIL,
        ProcInteriorPreset::LegendSanctuary => &LEGEND_SANCTUARY_RAIL,
        ProcInteriorPreset::BurgerFrontier => &BURGER_FRONTIER_RAIL,
        ProcInteriorPreset::ViceroyVault => &VICEROY_VAULT_RAIL,
        ProcInteriorPreset::GlacierCellar => &GLACIER_CELLAR_RAIL,
        ProcInteriorPreset::BasaltHearth => &BASALT_HEARTH_RAIL,
        ProcInteriorPreset::AtelierEmporium => &ATELIER_EMPORIUM_RAIL,
        _ => &ALPINE_RAIL,
    }
}

/// Curated unbroken `v42` Catmull-Rom `Plan-Séquence` rails for the Alpine Peak Castle Heritage Hotel
/// (coordinates relative to `CitadelPlan::anchor`, with `courtyard_dy = 2.0`, `hall_dy = 5.2`).
pub fn peak_castle_rail_keyframes(arrival_focus: bool) -> &'static [RailKeyframe] {
    static PEAK_CASTLE_HALL_RAIL: [RailKeyframe; 5] = [
        // 1. Opening past Claire at the oak Concierge Reception Desk beneath the brass check-in plaque
        RailKeyframe {
            eye: Vec3::new(-9.30, 7.05, -14.20),
            target: Vec3::new(-5.60, 6.75, -18.20),
            fov_deg: 52.0,
        },
        // 2. Gliding down the stone nave beside candlelit Heritage Banquet Tables (Elena & strolling Sommelier)
        RailKeyframe {
            eye: Vec3::new(-5.40, 6.98, -15.60),
            target: Vec3::new(-0.40, 6.58, -19.10),
            fov_deg: 50.0,
        },
        // 3. Passing Julien reading by the South Banquet Table toward the blazing Hooded Stone Hearth
        RailKeyframe {
            eye: Vec3::new(0.45, 6.95, -19.80),
            target: Vec3::new(2.80, 6.55, -16.80),
            fov_deg: 48.0,
        },
        // 4. Dramatic reverse nave sweep beneath circular wrought-iron wheel chandeliers & Gothic rib vaults
        RailKeyframe {
            eye: Vec3::new(6.10, 7.60, -14.80),
            target: Vec3::new(-2.40, 7.60, -18.40),
            fov_deg: 54.0,
        },
        // 5. Monumental vaulted reveal framing Concierge Desk, twin candlelit banquet tables & live holiday cast
        RailKeyframe {
            eye: Vec3::new(-8.60, 9.05, -14.80),
            target: Vec3::new(4.80, 8.00, -18.60),
            fov_deg: 56.0,
        },
    ];

    static PEAK_CASTLE_ARRIVAL_RAIL: [RailKeyframe; 4] = [
        // 1. Porte-Cochere Motor Court approach past parked touring sedans, stone bollards & arrival lanterns
        RailKeyframe {
            eye: Vec3::new(-6.60, 4.15, 52.60),
            target: Vec3::new(0.40, 3.65, 44.20),
            fov_deg: 52.0,
        },
        // 2. Close welcome under slate canopy: Marcus arriving with Leather Briefcase greeted by Valet Host Julien
        RailKeyframe {
            eye: Vec3::new(-1.80, 3.75, 48.60),
            target: Vec3::new(0.80, 3.45, 42.80),
            fov_deg: 48.0,
        },
        // 3. Sweeping past the Porte-Cochere down the arched gorge viaduct toward twin Barbican drum towers
        RailKeyframe {
            eye: Vec3::new(4.60, 4.25, 46.20),
            target: Vec3::new(-0.40, 6.80, 26.00),
            fov_deg: 52.0,
        },
        // 4. Heroic Cordillera alpine castle crane reveal uniting viaduct, conical slate spires & glaciated summits
        RailKeyframe {
            eye: Vec3::new(7.20, 7.80, 48.00),
            target: Vec3::new(0.0, 12.50, 8.00),
            fov_deg: 54.0,
        },
    ];

    if arrival_focus {
        &PEAK_CASTLE_ARRIVAL_RAIL
    } else {
        &PEAK_CASTLE_HALL_RAIL
    }
}

/// Curated unbroken 3D `Plan-Séquence` keyframes for open-world living towns & interiors
/// (`exp.proc_interior.is_none()`), anchored relative to the live player tile.
pub fn living_world_rail_keyframes(inside_building: bool) -> &'static [RailKeyframe] {
    static LIVING_INTERIOR_RAIL: [RailKeyframe; 5] = [
        RailKeyframe {
            eye: Vec3::new(-3.40, 2.15, 3.60),
            target: Vec3::new(0.40, 1.15, -0.40),
            fov_deg: 54.0,
        },
        RailKeyframe {
            eye: Vec3::new(-1.10, 2.25, 4.10),
            target: Vec3::new(0.20, 1.15, -0.60),
            fov_deg: 54.0,
        },
        RailKeyframe {
            eye: Vec3::new(2.20, 2.35, 3.55),
            target: Vec3::new(-0.20, 1.18, -0.35),
            fov_deg: 54.0,
        },
        RailKeyframe {
            eye: Vec3::new(3.60, 2.50, 1.20),
            target: Vec3::new(-0.40, 1.15, -0.10),
            fov_deg: 52.0,
        },
        RailKeyframe {
            eye: Vec3::new(1.80, 2.65, -2.10),
            target: Vec3::new(-0.30, 1.15, 0.50),
            fov_deg: 52.0,
        },
    ];

    static LIVING_TOWN_OUTDOOR_RAIL: [RailKeyframe; 5] = [
        // 1. Human street-level boulevard approach past storefronts, sidewalks & upgraded Cycles walkers
        RailKeyframe {
            eye: Vec3::new(-8.50, 2.45, 9.20),
            target: Vec3::new(1.50, 1.80, -1.50),
            fov_deg: 52.0,
        },
        // 2. Smooth sidewalk glide past civic frontage & botanical street trees
        RailKeyframe {
            eye: Vec3::new(-1.80, 3.10, 10.80),
            target: Vec3::new(1.20, 2.20, -2.50),
            fov_deg: 52.0,
        },
        // 3. Diagonal oblique rise across town intersection & rooflines
        RailKeyframe {
            eye: Vec3::new(6.40, 6.20, 12.60),
            target: Vec3::new(-0.80, 2.60, -4.50),
            fov_deg: 52.0,
        },
        // 4. Elevated architectural sweep exposing multi-block urban morphology & green corridors
        RailKeyframe {
            eye: Vec3::new(12.20, 11.20, 17.80),
            target: Vec3::new(-2.00, 2.80, -10.00),
            fov_deg: 50.0,
        },
        // 5. High crane reveal across the seamless 6.14 km Ring-3 open-world horizon (zero map-box edge!)
        RailKeyframe {
            eye: Vec3::new(3.50, 16.40, 24.50),
            target: Vec3::new(-1.00, 2.40, -22.00),
            fov_deg: 48.0,
        },
    ];

    if inside_building {
        &LIVING_INTERIOR_RAIL
    } else {
        &LIVING_TOWN_OUTDOOR_RAIL
    }
}

/// Report 48 static oblique human eye-level `3/4` CinemaScope hero pose for `--cinema-scope` photos.
pub fn cinema_scope_hero_pose(preset: ProcInteriorPreset) -> Option<(Vec3, Vec3, f32)> {
    match preset {
        ProcInteriorPreset::RueDeSeineBlock => Some((
            // Oblique 33mm Parisian boulevard frame cleanly on the wet cobblestone roadway:
            // foreground bollards + glossy 2K cobblestone puddles + BOTH backlit Truffaut & Varda
            // posters + 34 Edison marquee + Konbini doorway + receding Haussmann bays!
            Vec3::new(-11.20, 1.85, 8.25),
            Vec3::new(2.20, 2.75, -0.80),
            50.0,
        )),
        ProcInteriorPreset::NuclearTwin => Some((
            // Oblique low catwalk frame looking cleanly OVER safety-yellow rails & 3 red gate valves
            // with bolted stainless main-steam pipes framing the left wing, wet 2K dawn concrete apron,
            // full-body NRC safety engineers, 2K weathered steel hall, and twin 2K concrete domes & towers!
            Vec3::new(-9.20, 2.85, 11.40),
            Vec3::new(0.80, 3.65, -4.80),
            54.0,
        )),
        ProcInteriorPreset::CharacterCast => Some((
            // Crisp theatrical 44 deg full-courtyard framing of all 4 v40 12-behavior heroes + clean header plaque
            Vec3::new(0.0, 1.56, 4.85),
            Vec3::new(0.0, 1.24, -0.10),
            44.0,
        )),
        _ => None,
    }
}

/// `PostUpdate` set for CinemaScope grade & rail so resident follow-cam runs cleanly afterwards.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CinemaScopePostSet;

#[derive(Default, Clone, Copy, Debug)]
pub struct CinemaScopePlugin;

/// In Bevy 0.20.1 the lower crossover of sectional_color_grading
/// interpolates the highlight channel into the midtones. Separate contrast
/// slopes cause a hard step across skin and plaster near linear grey 0.10.
/// Keep a common transfer curve here and model the portrait with the lights.
fn portrait_grade(g: &mut ColorGrading) {
    g.global.post_saturation = 0.994;
    for section in g.all_sections_mut() {
        *section = default();
        section.gain = 1.015;
    }
}

struct CameraGrade {
    entity: Entity,
    exposure: Option<f32>,
    bloom: Option<[f32; 4]>,
    grading: Option<ColorGrading>,
    contact: Option<(f32, f32)>,
    occlusion: Option<(f32, f32)>,
}

#[derive(Default, Resource)]
struct BeforeCinema(Vec<CameraGrade>);

/// Undo only the properties owned by this pass. Lighting can skip a steady frame.
/// The next update or a mode change must still start at the ungraded exposure.
#[allow(clippy::type_complexity)]
fn restore_before_cinema(
    mut snapshots: ResMut<BeforeCinema>,
    mut cameras: Query<
        (
            Option<&mut Exposure>,
            Option<&mut Bloom>,
            Option<&mut ColorGrading>,
            Option<&mut bevy::pbr::ContactShadows>,
            Option<&mut bevy::pbr::ScreenSpaceAmbientOcclusion>,
        ),
        With<Camera3d>,
    >,
) {
    for saved in snapshots.0.drain(..) {
        let Ok((exposure, bloom, grading, contact, occlusion)) = cameras.get_mut(saved.entity)
        else {
            continue;
        };
        if let (Some(mut current), Some((len, thickness))) = (contact, saved.contact) {
            current.length = len;
            current.thickness = thickness;
        }
        if let (Some(mut current), Some((radius, thickness))) = (occlusion, saved.occlusion) {
            current.radius = radius;
            current.constant_object_thickness = thickness;
        }
        if let (Some(mut current), Some(base)) = (exposure, saved.exposure) {
            current.ev100 = base;
        }
        if let (Some(mut current), Some(base)) = (bloom, saved.bloom) {
            current.intensity = base[0];
            current.low_frequency_boost = base[1];
            current.low_frequency_boost_curvature = base[2];
            current.high_pass_frequency = base[3];
        }
        if let (Some(mut current), Some(base)) = (grading, saved.grading) {
            current.global.post_saturation = base.global.post_saturation;
            current.shadows = base.shadows;
            current.midtones = base.midtones;
            current.highlights = base.highlights;
        }
    }
}

impl Plugin for CinemaScopePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CinemaScopeState>()
            .init_resource::<BeforeCinema>()
            .add_systems(First, restore_before_cinema)
            .add_systems(Startup, setup_cinema_scope_overlay)
            .add_systems(
                Update,
                (handle_cinema_scope_keys, hot_reload_film_spec_system)
                    .chain()
                    .in_set(SimSet::Hud)
                    .before(crate::hud::interact::InteractHudSet),
            )
            .add_systems(
                PostUpdate,
                (sync_cinema_scope_overlay, apply_cinema_scope_grade_and_rail)
                    .chain()
                    .in_set(CinemaScopePostSet)
                    // Both the frustum and the extracted clip matrix must use
                    // this frame's final lens, including a cut to a portrait.
                    .before(bevy::camera::CameraUpdateSystems)
                    .before(bevy::transform::TransformSystems::Propagate),
            );
    }
}

/// Reload only when a configured film has changed. Keep the last good version on failure.
pub fn poll_reload_film_spec(state: &mut CinemaScopeState) -> bool {
    let Some(path) = state.film_spec_path.as_deref() else {
        return false;
    };
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let Ok(mtime) = meta.modified() else {
        return false;
    };
    if state.film_spec_mtime == Some(mtime) {
        return false;
    }
    match reload_film_spec_from_disk(path) {
        Ok(spec) => {
            info!(
                target: "cinema_scope",
                "Loaded Lisp film spec {} ({} shots, {}fps)",
                path.display(),
                spec.shots.len(),
                spec.fps
            );
            state.film_spec = Some(spec);
            state.film_spec_mtime = Some(mtime);
            true
        }
        Err(err) => {
            warn!(
                target: "cinema_scope",
                "Keeping previous film spec; failed reloading {}: {err}",
                path.display()
            );
            state.film_spec_mtime = Some(mtime);
            false
        }
    }
}

fn reload_film_spec_from_disk(path: &Path) -> Result<crate::lisp_film::FilmSpec, String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)
        .and_then(|file| {
            file.take(crate::lisp_film::MAX_LISP_SPEC_BYTES as u64 + 1)
                .read_to_string(&mut text)
        })
        .map_err(|e| e.to_string())?;
    crate::lisp_film::load_film_spec(&text)
}

fn eval_active_film_spec(
    spec: &crate::lisp_film::FilmSpec,
    elapsed_s: f32,
) -> (f32, crate::lisp_film::CameraEval) {
    let fps = spec.fps.max(1);
    let total = spec.total_frames.max(1);
    let frame = ((elapsed_s.max(0.0) * fps as f32).floor() as u32) % total;
    (
        spec.exposure,
        crate::lisp_film::eval_shot_camera(spec, frame),
    )
}

fn hot_reload_film_spec_system(
    time: Res<Time<Real>>,
    mut elapsed: Local<f32>,
    mut state: ResMut<CinemaScopeState>,
) {
    if state.film_spec_path.is_none() {
        return;
    }
    *elapsed += time.delta_secs();
    if *elapsed >= 0.5 {
        *elapsed = 0.0;
        poll_reload_film_spec(&mut state);
    }
}

fn setup_cinema_scope_overlay(
    mut commands: Commands,
    launch: Option<Res<CinemaScopeLaunch>>,
    hud: Option<Res<crate::HudVisibility>>,
    mut state: ResMut<CinemaScopeState>,
) {
    if let Some(cfg) = launch {
        state.enabled = cfg.enabled || cfg.rail_duration_s.is_some();
        state.cinema_35mm = cfg.cinema_35mm;
        state.film_spec_path = cfg.film_spec.clone();
        if let Some(dur) = cfg.rail_duration_s {
            state.rail_active = true;
            state.rail_duration_s = dur.clamp(3.0, 60.0);
        }
        poll_reload_film_spec(&mut state);
        state.dirty = true;
    }
    let hud_hidden = hud.as_deref().is_some_and(|h| h.0 == Visibility::Hidden);
    let vis = if state.enabled && !hud_hidden {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };

    // Exact 2.39:1 CinemaScope obsidian theatrical mattes (`16.5%` top + `16.5%` bottom in 16:10 -> `1440×603` aperture!)
    for is_top in [true, false] {
        commands.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: if is_top { Val::Px(0.0) } else { Val::Auto },
                bottom: if is_top { Val::Auto } else { Val::Px(0.0) },
                height: Val::Percent(16.5),
                ..default()
            },
            BackgroundColor(Color::srgb(0.015, 0.018, 0.024)),
            GlobalZIndex(crate::hud::layers::Z_CINEMA_SCOPE),
            CinemaLetterboxBar,
            vis,
        ));
    }
}

fn handle_cinema_scope_keys(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut state: ResMut<CinemaScopeState>,
    cameras: Query<&DepthOfField, With<Camera3d>>,
) {
    let Some(keys) = keys else {
        return;
    };
    if crate::shortcut(&keys) == Some(crate::Shortcut::Cinema) {
        state.enabled = !state.enabled;
        state.dirty = true;
    }
    if crate::shortcut(&keys) == Some(crate::Shortcut::Focus) && state.cinema_35mm {
        // Lock the lens the player actually saw, including the followed actor or directed shot.
        if state.focus_locked {
            state.focus_locked = false;
        } else if let Ok(lens) = cameras.single() {
            state.locked_focus_distance_m = lens.focal_distance;
            state.focus_locked = true;
        }
    }
}

fn sync_cinema_scope_overlay(
    mut state: ResMut<CinemaScopeState>,
    hud: Option<Res<crate::HudVisibility>>,
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    mut bars: Query<&mut Visibility, With<CinemaLetterboxBar>>,
) {
    let hidden = hud.as_deref().is_some_and(|h| h.0 == Visibility::Hidden)
        || crate::region_map_ui::is_open(map.as_deref());
    let vis = if state.enabled && !hidden {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    state.dirty = false;
    for mut v in &mut bars {
        v.set_if_neq(vis);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn apply_cinema_scope_grade_and_rail(
    mut commands: Commands,
    mut snapshots: ResMut<BeforeCinema>,
    time: Res<Time>,
    mut state: ResMut<CinemaScopeState>,
    expedition: Option<Res<Expedition>>,
    circadian: Option<Res<CircadianLightingState>>,
    quality: Option<Res<crate::QualityTier>>,
    follow: Option<Res<crate::life_sim_hud::ResidentFollowCamState>>,
    exchange: Option<Res<crate::shop_encounter::Framing>>,
    walker: Query<&Transform, (With<crate::ExplorerView>, Without<Camera3d>)>,
    mut cameras: Query<
        (
            Entity,
            &mut Transform,
            &mut Projection,
            Option<&mut Exposure>,
            Option<&mut Bloom>,
            Option<&mut ColorGrading>,
            Option<&mut bevy::pbr::ContactShadows>,
            Option<&mut bevy::pbr::ScreenSpaceAmbientOcclusion>,
            Option<&mut DepthOfField>,
        ),
        With<Camera3d>,
    >,
) {
    let follow_frame = follow.as_deref().and_then(|f| f.frame);
    let dialogue = exchange.as_deref().and_then(|e| e.shot);
    let aisle = dialogue.is_none()
        && follow_frame.is_none()
        && !state.enabled
        && !state.rail_active
        && state.film_spec.is_none()
        && expedition.as_deref().is_some_and(|e| {
            e.is_archviz()
                && !e.force_exterior
                && e.camera_focus.is_none()
                && e.studio_camera_offset.is_none()
                && crate::shop_encounter::in_shop(e)
        });
    if !state.enabled
        && !state.rail_active
        && !state.cinema_35mm
        && state.film_spec.is_none()
        && follow_frame.is_none()
        && dialogue.is_none()
        && !aisle
    {
        return;
    }

    let dt = time.delta_secs();
    if state.rail_active {
        state.rail_elapsed_s += dt;
    }
    if state.film_spec.is_some() {
        state.film_elapsed_s += dt;
    }

    let Some(exp) = expedition.as_deref() else {
        return;
    };
    let (base, active_keys, static_hero_pose) = if let Some(cfg) = exp.proc_interior {
        let y_lift = match cfg.preset {
            ProcInteriorPreset::RueDeSeineBlock
            | ProcInteriorPreset::KonbiniInterior
            | ProcInteriorPreset::CharacterCast => 0.38,
            ProcInteriorPreset::AlpinePilgrim
            | ProcInteriorPreset::GlacialLake
            | ProcInteriorPreset::NuclearTwin => 0.58,
            _ => 0.0,
        };
        let base = Vec3::new(
            cfg.anchor.x as f32 - ground(exp.render_origin).x,
            cfg.base_y + y_lift,
            cfg.anchor.y as f32 - ground(exp.render_origin).z,
        );
        (
            base,
            cinema_rail_keyframes(cfg.preset),
            cinema_scope_hero_pose(cfg.preset),
        )
    } else if let sandbox_world::WorldSource::Region(region) = exp.world.worldgen()
        && region.features().geology_v3
        && matches!(
            exp.castle_focus,
            Some(
                crate::CastleVisitFocus::GreatHall
                    | crate::CastleVisitFocus::Arrival
                    | crate::CastleVisitFocus::Bridge
                    | crate::CastleVisitFocus::Courtyard
            )
        )
    {
        let castle = worldgen::citadel::peak_castle_for_seed(region.seed());
        let ro = ground(exp.render_origin);
        let base = Vec3::new(
            castle.anchor.x as f32 - ro.x,
            castle.base_elevation_m,
            castle.anchor.y as f32 - ro.z,
        );
        let is_arrival = !matches!(exp.castle_focus, Some(crate::CastleVisitFocus::GreatHall));
        (base, peak_castle_rail_keyframes(is_arrival), None)
    } else {
        let inside = exp.world.active_building_plan().is_some();
        let p = ground(exp.world.player()) - ground(exp.render_origin);
        let floor_y = if inside {
            crate::assembly_view::FLOOR
        } else {
            crate::assembly_view::terrain_y(&exp.world, exp.render_origin, p.x, p.z)
        };
        (
            Vec3::new(p.x, floor_y, p.z),
            living_world_rail_keyframes(inside),
            None,
        )
    };

    let is_castle_hall = exp.proc_interior.is_none()
        && matches!(exp.castle_focus, Some(crate::CastleVisitFocus::GreatHall));
    let is_paris_nocturne = matches!(
        exp.proc_interior.map(|c| c.preset),
        Some(ProcInteriorPreset::RueDeSeineBlock | ProcInteriorPreset::KonbiniInterior)
    );
    let hour = circadian
        .as_deref()
        .map_or(20.2, |c| f32::from(c.minute_of_day) / 60.0);
    let is_daytime = (7.5..=17.5).contains(&hour);

    let active_lisp_eval = state
        .film_spec
        .as_ref()
        .filter(|spec| !spec.shots.is_empty())
        .map(|spec| eval_active_film_spec(spec, state.film_elapsed_s));

    for (cam_entity, mut tf, mut proj, exposure, bloom, grading, contact, occlusion, dof) in
        &mut cameras
    {
        let paired = dialogue.is_some()
            && active_lisp_eval.is_none()
            && !state.rail_active
            && exp.is_archviz();
        if state.enabled || state.cinema_35mm || paired || aisle {
            snapshots.0.push(CameraGrade {
                entity: cam_entity,
                contact: contact
                    .as_deref()
                    .filter(|_| paired || aisle)
                    .map(|s| (s.length, s.thickness)),
                occlusion: occlusion
                    .as_deref()
                    .filter(|_| paired || aisle)
                    .map(|s| (s.radius, s.constant_object_thickness)),
                exposure: exposure
                    .as_deref()
                    .filter(|_| state.enabled || paired || aisle)
                    .map(|e| e.ev100),
                bloom: bloom.as_deref().map(|b| {
                    [
                        b.intensity,
                        b.low_frequency_boost,
                        b.low_frequency_boost_curvature,
                        b.high_pass_frequency,
                    ]
                }),
                grading: grading
                    .as_deref()
                    .filter(|_| state.enabled || paired || aisle)
                    .cloned(),
            });
        }
        if paired || aisle {
            // Furniture-scale contact shadows treat a lip or a finger as
            // eight centimetres thick. Use the scale of the photographed
            // detail and preserve absent features on low tiers.
            if let Some(mut shadow) = contact {
                shadow.length = shadow.length.min(0.065);
                shadow.thickness = shadow.thickness.min(0.008);
            }
            if let Some(mut ao) = occlusion {
                ao.radius = ao.radius.min(0.155);
                ao.constant_object_thickness = ao.constant_object_thickness.min(0.036);
            }
            if let Some(mut meter) = exposure
                && !exp.force_exterior
                && exp.world.active_building_plan().is_some()
            {
                // Hold the walls below the faces. The window, sky bounce
                // and return are calibrated together in light_pair.
                meter.ev100 += if paired { 2.535 } else { 0.72 };
            }
            if let Some(mut glow) = bloom {
                glow.intensity = 0.065;
            }
            if let Some(mut g) = grading {
                portrait_grade(&mut g);
            }
        } else if state.enabled {
            if let Some(mut exp_c) = exposure {
                exp_c.ev100 = crate::camera_lens::exposure_ev(
                    exp_c.ev100,
                    is_castle_hall,
                    is_daytime,
                    is_paris_nocturne,
                    active_lisp_eval.as_ref().map_or(0.0, |(bias, _)| *bias),
                );
            }
            if let Some(mut b) = bloom {
                b.intensity = if is_daytime { 0.11 } else { 0.16 };
                b.low_frequency_boost = 0.65;
                b.low_frequency_boost_curvature = 0.88;
                b.high_pass_frequency = 0.94;
            }
            if let Some(mut g) = grading {
                g.global.post_saturation = if is_daytime { 1.09 } else { 1.11 };
                g.midtones.contrast = if is_daytime { 1.07 } else { 1.18 };
                g.shadows.contrast = if is_daytime { 1.02 } else { 1.10 };
                g.shadows.gain = if is_daytime { 1.08 } else { 0.94 };
                g.highlights.gain = if is_daytime { 1.02 } else { 1.04 };
            }
        } else if state.cinema_35mm
            && let Some(mut b) = bloom
        {
            b.intensity = if is_daytime { 0.09 } else { 0.14 };
            b.low_frequency_boost = 0.65;
            b.low_frequency_boost_curvature = 0.85;
            b.high_pass_frequency = 0.92;
        }

        // 2. Hot-reloaded Lisp Director (`--film-spec`), Catmull-Rom `Plan-Séquence` Rail, OR static CinemaScope pose
        // World coordinates include the parcel pad and storey. A generic
        // floor height can put the focal plane many metres behind a shop.
        // Follow the interpolated body while walking between logical tiles.
        let mut subject = if aisle {
            walker
                .single()
                .map(|tf| tf.translation)
                .unwrap_or_else(|_| {
                    crate::explorer_position(&exp.world) - ground(exp.render_origin)
                })
                + crate::shop_encounter::sole_offset(exp)
                + Vec3::Y * 1.41
        } else {
            base + Vec3::Y * 1.35
        };
        let mut f_stop = if aisle { 4.4_f32 } else { 2.2_f32 };

        if let Some((_, ref eval)) = active_lisp_eval {
            let eye_w = base + Vec3::from_array(eval.pos);
            let tgt_w = base + Vec3::from_array(eval.look);
            let mut cam_tf = Transform::from_translation(eye_w).looking_at(tgt_w, Vec3::Y);
            if eval.roll_rad.abs() > 1e-5 {
                cam_tf.rotate_local_z(eval.roll_rad);
            }
            *tf = cam_tf;
            if let Projection::Perspective(ref mut p) = *proj {
                p.fov = eval.fov_y_rad;
            }
            subject = tgt_w;
            if eval.aperture > 1e-4 {
                f_stop = (0.035 / eval.aperture).clamp(1.4, 16.0);
            }
        } else if state.rail_active && exp.is_archviz() {
            let keys = active_keys;
            let eyes: Vec<Vec3> = keys.iter().map(|k| k.eye).collect();
            let targets: Vec<Vec3> = keys.iter().map(|k| k.target).collect();
            let raw_u = (state.rail_elapsed_s / state.rail_duration_s.max(1.0)).clamp(0.0, 1.0);
            // Hybrid linear + smoothstep ease (`du/dt >= 0.25` at endpoints so long 22s takes never stall!)
            let smooth = raw_u * raw_u * (3.0 - 2.0 * raw_u);
            let u = 0.25 * raw_u + 0.75 * smooth;
            let eye_w = base + eval_catmull_rom_vec3(&eyes, u);
            let tgt_w = base + eval_catmull_rom_vec3(&targets, u);
            *tf = Transform::from_translation(eye_w).looking_at(tgt_w, Vec3::Y);
            subject = tgt_w;

            let fov_idx = (u * (keys.len() - 1) as f32).clamp(0.0, (keys.len() - 1) as f32);
            let i0 = (fov_idx.floor() as usize).min(keys.len() - 1);
            let i1 = (i0 + 1).min(keys.len() - 1);
            let frac = fov_idx - i0 as f32;
            let fov_deg = keys[i0].fov_deg + (keys[i1].fov_deg - keys[i0].fov_deg) * frac;
            if let Projection::Perspective(ref mut p) = *proj {
                p.fov = fov_deg.to_radians();
            }
        } else if let Some(shot) = dialogue.filter(|_| exp.is_archviz()) {
            *tf = Transform::from_translation(shot.eye).looking_at(shot.look, Vec3::Y);
            subject = shot.focus;
            f_stop = shot.aperture;
            if let Projection::Perspective(ref mut p) = *proj {
                p.fov = shot.fov;
            }
        } else if let Some(frame) = follow_frame.filter(|_| exp.is_archviz()) {
            *tf = Transform::from_translation(frame.eye).looking_at(frame.look, Vec3::Y);
            subject = frame.subject;
            if let Projection::Perspective(ref mut p) = *proj {
                p.fov = frame.fov_y(state.cinema_35mm);
            }
        } else if state.enabled
            && exp.is_archviz()
            && exp.archviz_yaw_deg.is_none()
            && let Some((eye_l, tgt_l, fov_deg)) = static_hero_pose
        {
            let orbit_rad = if exp.camera_orbit_deg.abs() > 0.01 {
                let t = (exp.camera_orbit_elapsed / 12.0).clamp(0.0, 1.0);
                let s = t * t * (3.0 - 2.0 * t);
                s * exp.camera_orbit_deg.to_radians()
            } else {
                0.0
            };
            let eye_w = base + eye_l;
            let tgt_w = base + tgt_l;
            let mut pose = Transform::from_translation(eye_w).looking_at(tgt_w, Vec3::Y);
            if orbit_rad.abs() > 1e-4 {
                pose.rotate_y(orbit_rad);
            }
            *tf = pose;
            subject = tgt_w;
            if let Projection::Perspective(ref mut p) = *proj {
                p.fov = fov_deg.to_radians();
            }
        }

        // 3. `--cinema-35mm` Cooke `f/2.2` Depth of Field + `F3` Focus Lock
        // On `QualityTier::High` (where VolumetricFog + SSR + SSAO High are active), use separable
        // Gaussian DoF (`max_coc = 14.0`) to keep high-crowd routes responsive while preserving
        // bokeh disc highlights on Balanced cinema portraits.
        let use_gaussian = matches!(quality.as_deref().copied(), Some(crate::QualityTier::High));
        let dof_mode = if use_gaussian {
            DepthOfFieldMode::Gaussian
        } else {
            DepthOfFieldMode::Bokeh
        };
        let max_coc = if use_gaussian { 14.0 } else { 22.0 };
        if state.cinema_35mm && matches!(*proj, Projection::Perspective(_)) {
            // Project onto the final camera axis after all pose, orbit and lens choices.
            let focus_distance_m = if state.focus_locked {
                state.locked_focus_distance_m
            } else {
                crate::camera_lens::subject_depth(tf.translation, *tf.forward(), subject)
                    .or_else(|| dof.as_deref().map(|lens| lens.focal_distance))
                    .unwrap_or(3.0)
            };
            if let Some(mut d) = dof {
                d.mode = dof_mode;
                d.focal_distance = focus_distance_m;
                d.sensor_height = crate::camera_lens::SENSOR_HEIGHT_M;
                d.aperture_f_stops = f_stop;
                d.max_circle_of_confusion_diameter = max_coc;
            } else {
                commands.entity(cam_entity).insert(DepthOfField {
                    mode: dof_mode,
                    focal_distance: focus_distance_m,
                    sensor_height: crate::camera_lens::SENSOR_HEIGHT_M,
                    aperture_f_stops: f_stop,
                    max_circle_of_confusion_diameter: max_coc,
                    ..default()
                });
            }
        } else if state.cinema_35mm && dof.is_some() {
            commands.entity(cam_entity).remove::<DepthOfField>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn return_to_gameplay_restores_the_camera_shadow_scale_once() {
        use bevy::pbr::{ContactShadows, ScreenSpaceAmbientOcclusion};
        let mut app = App::new();
        let mut old = ColorGrading::default();
        old.shadows.contrast = 1.05;
        old.midtones.gamma = 0.97;
        old.highlights.saturation = 1.07;
        let mut portrait = old.clone();
        portrait_grade(&mut portrait);
        assert_eq!(portrait.shadows, portrait.midtones);
        assert_eq!(portrait.shadows, portrait.highlights);
        let e = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Exposure { ev100: 10.23 },
                portrait,
                ContactShadows {
                    length: 0.065,
                    thickness: 0.008,
                    ..default()
                },
                ScreenSpaceAmbientOcclusion {
                    radius: 0.155,
                    constant_object_thickness: 0.036,
                    ..default()
                },
            ))
            .id();
        app.insert_resource(BeforeCinema(vec![CameraGrade {
            entity: e,
            exposure: Some(8.93),
            grading: Some(old.clone()),
            bloom: None,
            contact: Some((0.35, 0.08)),
            occlusion: Some((0.72, 0.25)),
        }]))
        .add_systems(First, restore_before_cinema);
        app.update();
        assert_eq!(
            app.world()
                .get::<ColorGrading>(e)
                .expect("restoring a shot preserves the camera controls"),
            &old
        );
        let shadow = app
            .world()
            .get::<ContactShadows>(e)
            .expect("restoring a shot preserves the camera controls");
        let ao = app
            .world()
            .get::<ScreenSpaceAmbientOcclusion>(e)
            .expect("restoring a shot preserves the camera controls");
        assert_eq!((shadow.length, shadow.thickness), (0.35, 0.08));
        assert_eq!((ao.radius, ao.constant_object_thickness), (0.72, 0.25));
        assert_eq!(
            app.world()
                .get::<Exposure>(e)
                .expect("restoring a shot preserves the camera controls")
                .ev100,
            8.93
        );
        app.world_mut()
            .get_mut::<Exposure>(e)
            .expect("restoring a shot preserves the camera controls")
            .ev100 = 9.5;
        app.update();
        assert_eq!(
            app.world()
                .get::<Exposure>(e)
                .expect("restoring a shot preserves the camera controls")
                .ev100,
            9.5
        );
    }

    #[test]
    fn catmull_rom_plan_sequence_rail_is_continuous_and_bounded_across_all_zones() {
        for preset in [
            ProcInteriorPreset::RueDeSeineBlock,
            ProcInteriorPreset::NuclearTwin,
            ProcInteriorPreset::AlpinePilgrim,
            ProcInteriorPreset::GlacialLake,
            ProcInteriorPreset::CharacterCast,
            ProcInteriorPreset::BearKitchen,
            ProcInteriorPreset::LegendSanctuary,
            ProcInteriorPreset::BurgerFrontier,
            ProcInteriorPreset::ViceroyVault,
            ProcInteriorPreset::GlacierCellar,
            ProcInteriorPreset::BasaltHearth,
            ProcInteriorPreset::AtelierEmporium,
        ] {
            let keys = cinema_rail_keyframes(preset);
            assert!(keys.len() >= 4);
            let eyes: Vec<Vec3> = keys.iter().map(|k| k.eye).collect();
            let mut prev = eval_catmull_rom_vec3(&eyes, 0.0);
            assert!((prev - keys[0].eye).length() < 1e-4);
            for step in 1..=100 {
                let u = step as f32 / 100.0;
                let cur = eval_catmull_rom_vec3(&eyes, u);
                assert!(cur.is_finite());
                assert!(
                    (cur - prev).length() < 1.2,
                    "Discontinuous jump on {preset:?} rail at u={u:.2}"
                );
                prev = cur;
            }
            assert!((prev - keys[keys.len() - 1].eye).length() < 1e-4);
        }
        for inside in [false, true] {
            let keys = living_world_rail_keyframes(inside);
            assert!(keys.len() >= 5);
            let eyes: Vec<Vec3> = keys.iter().map(|k| k.eye).collect();
            let mut prev = eval_catmull_rom_vec3(&eyes, 0.0);
            for step in 1..=100 {
                let cur = eval_catmull_rom_vec3(&eyes, step as f32 / 100.0);
                assert!(cur.is_finite() && (cur - prev).length() < 1.2);
                prev = cur;
            }
        }
        for arrival in [false, true] {
            let keys = peak_castle_rail_keyframes(arrival);
            assert!(keys.len() >= 4);
            let eyes: Vec<Vec3> = keys.iter().map(|k| k.eye).collect();
            let mut prev = eval_catmull_rom_vec3(&eyes, 0.0);
            for step in 1..=100 {
                let cur = eval_catmull_rom_vec3(&eyes, step as f32 / 100.0);
                assert!(cur.is_finite() && (cur - prev).length() < 1.2);
                prev = cur;
            }
        }
    }

    #[test]
    fn film_spec_no_change_and_oversize_keep_last_good_version() {
        let dir = std::env::temp_dir().join(format!(
            "survival_lab_film_hot_reload_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let path = dir.join("test_film.lisp");
        let spec_v1 = r#"
(deffilm hot "hot_v1")
(defrender (fps 24) (total-frames 48))
(defshots (shot 1 "s1" 0 48 35.0 50.0 0.0 0.0 2.0 8.0 0.0 2.0 8.0 0.0 1.2 0.0 0.0 1.2 0.0 0.0 0.0 0.016))
"#;
        std::fs::write(&path, spec_v1).expect("write v1");

        let mut state = CinemaScopeState {
            film_spec_path: Some(path.clone()),
            ..default()
        };
        assert!(poll_reload_film_spec(&mut state));
        assert_eq!(
            state.film_spec.as_ref().map(|s| s.title.as_str()),
            Some("hot_v1")
        );

        assert!(!poll_reload_film_spec(&mut state));
        std::fs::write(&path, vec![b' '; crate::lisp_film::MAX_LISP_SPEC_BYTES + 1])
            .expect("oversize");
        state.film_spec_mtime = None;
        assert!(!poll_reload_film_spec(&mut state));
        assert_eq!(
            state.film_spec.as_ref().map(|s| s.title.as_str()),
            Some("hot_v1")
        );

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn cinema_scope_letterbox_bars_honor_f2_hud_visibility_and_map_modal() {
        let mut app = App::new();
        app.insert_resource(CinemaScopeState {
            enabled: true,
            dirty: false,
            ..default()
        })
        .insert_resource(crate::HudVisibility(Visibility::Inherited))
        .init_resource::<crate::region_map_ui::RegionMapState>()
        .add_systems(Startup, setup_cinema_scope_overlay)
        .add_systems(PostUpdate, sync_cinema_scope_overlay);
        app.update();

        let bar_states = |app: &mut App| -> Vec<(Visibility, i32)> {
            let world = app.world_mut();
            let mut q =
                world.query_filtered::<(&Visibility, &GlobalZIndex), With<CinemaLetterboxBar>>();
            q.iter(world).map(|(v, z)| (*v, z.0)).collect()
        };
        let initial = bar_states(&mut app);
        assert_eq!(initial.len(), 2);
        assert!(
            initial.iter().all(
                |&(v, z)| v == Visibility::Inherited && z == crate::hud::layers::Z_CINEMA_SCOPE
            )
        );

        // Pressing F2 hides HUD -> CinemaScope bars must hide even with dirty == false.
        app.world_mut().resource_mut::<crate::HudVisibility>().0 = Visibility::Hidden;
        app.update();
        assert!(
            bar_states(&mut app)
                .iter()
                .all(|&(v, _)| v == Visibility::Hidden)
        );

        // Restoring F2 unhides CinemaScope bars.
        app.world_mut().resource_mut::<crate::HudVisibility>().0 = Visibility::Inherited;
        app.update();
        assert!(
            bar_states(&mut app)
                .iter()
                .all(|&(v, _)| v == Visibility::Inherited)
        );

        // Opening [M] regional atlas temporarily hides CinemaScope letterbox bars.
        app.world_mut()
            .resource_mut::<crate::region_map_ui::RegionMapState>()
            .open = true;
        app.update();
        assert!(
            bar_states(&mut app)
                .iter()
                .all(|&(v, _)| v == Visibility::Hidden)
        );
    }
}
