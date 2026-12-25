//! `v30` Live Playable Vertical Slice 1 ("14 Rue de Seine / Metro Line 2"):
//! 1859 Parisian Haussmann Vertical Taper + Japanese *Shasen Seigen* Machiya Wing +
//! Walk-In `L3` `72/28` Konbini with **1,100+ Live Single-Draw-Call `120`-SKU Virtual Atlas** +
//! Live WGSL `ParallaxCityFacadeMaterial` + NFPA 130 Metro Headhouse + Deterministic XPBD Cloth.
//!
//! Directly instantiates `sandbox_world::city_block_slice::RealCityBlockSlice::canonical_rue_de_seine()`
//! and `worldgen::building_genome::BuildingGenomeId` into real RTX 4090 PBR Bevy 0.20.1 geometry.
//! Shared between `--visit rue-de-seine` (street ArchViz / cutaway) and `--visit konbini-interior`
//! (eye-level interior walk-in aisle) for 100% geometric `L1 -> L2 -> L3` parity!

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use sandbox_world::city_block_slice::{
    KonbiniLiveShelfState, RealCityBlockSlice, matched_parallax_room_palette,
};
use worldgen::building_genome::{BuildingGenomeId, CulturalStyle};
use worldgen::physics_oracle::{SettlingPropInput, settle_crate_goods};

use super::alpine_sanctuary::{
    build_tiled_box_mesh, build_tiled_ground_mesh, load_patchy_wet_pbr_material,
    load_tiled_pbr_material, load_weathered_facade_pbr_material,
};
use super::cloth_sim::{ClothCapsuleCollider, DynamicClothPatch, spawn_cloth_patch};
use super::signage::{DiegeticSign, SignStyle};
use super::sku_atlas::{SkuAtlasBatch, SkuPlacement, SkuShape, build_sku_atlas_material};
use super::surfaces::{
    FacadeWeatheringMaterial, ParallaxCityFacadeExt, ParallaxCityFacadeMaterial,
    ParallaxCityFacadeParams, PatchyWetnessMaterial,
};
use super::{Batch, ImportedFixture, Surface, color};
use crate::character_cast::{KonbiniPosApron, SiteCastRoot};
use crate::scene_kit::fixture_catalog::grounded_prop_y;
use sandbox_world::site_cast_sim::SiteCastSite;

fn add_glb(batch: &mut Batch, path: &'static str, pos: Vec3, yaw: f32, scale: f32) {
    let y = pos.y + grounded_prop_y(0.0, path) * scale;
    batch.imported_fittings.push(ImportedFixture {
        path,
        pose: Transform::from_translation(Vec3::new(pos.x, y, pos.z))
            .with_rotation(Quat::from_rotation_y(yaw))
            .with_scale(Vec3::splat(scale)),
    });
}

fn add_sku_glb(batch: &mut Batch, path: &'static str, pos: Vec3, yaw: f32, scale: f32) {
    batch.imported_fittings.push(ImportedFixture {
        path,
        pose: Transform::from_translation(pos)
            .with_rotation(Quat::from_rotation_y(yaw))
            .with_scale(Vec3::splat(scale)),
    });
}

/// Build the architectural shell, streetscape, `1859` Haussmann limestone masonry, Japanese
/// *Shasen Seigen* Machiya wing, NFPA 130 Metro headhouse, and walk-in `72/28` Konbini interior.
pub(super) fn build_rue_de_seine_scene(
    archviz: bool,
    interior_focus: bool,
    port_shock: bool,
) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights = Vec::new();

    // Exact `1859` Haussmann code floor taper from `worldgen::building_genome::CulturalStyle`.
    let storey_h = CulturalStyle::HaussmannParisian.storey_heights_m();
    let h_g = storey_h[0]; // 4.2m ground commercial
    let h_ent = storey_h[1]; // 2.5m low entresol
    let h_noble = storey_h[2]; // 3.6m prestigious etage noble
    let h_3rd = storey_h[3]; // 3.2m tapering 3rd floor
    let y_ent = h_g;
    let y_noble = y_ent + h_ent;
    let y_3rd = y_noble + h_noble;
    let y_cornice = y_3rd + h_3rd;

    // Curated ArchViz PBR palette (warm Lutetian limestone, Parisian shutter sage, zinc mansard, dark iron).
    let limestone = color([0.82, 0.77, 0.68], 1.0);
    let limestone_trim = color([0.90, 0.86, 0.78], 1.0);
    let limestone_base = color([0.62, 0.58, 0.52], 1.0);
    let shutter_sage = color([0.33, 0.44, 0.37], 1.0);
    let iron_dark = color([0.13, 0.14, 0.16], 1.0);
    let zinc_roof = color([0.28, 0.33, 0.38], 1.0);
    let brass_warm = color([0.84, 0.67, 0.28], 1.0);
    let cobble_wet = color([0.28, 0.30, 0.34], 1.0);
    let sidewalk_stone = color([0.58, 0.56, 0.52], 1.0);
    let konbini_floor = color([0.86, 0.84, 0.79], 1.0);
    let oak_warm = color([0.74, 0.56, 0.36], 1.0);
    let cedar_dark = color([0.44, 0.31, 0.21], 1.0);
    let cooler_white = color([0.88, 0.94, 0.99], 1.0);
    let cooler_frame = color([0.64, 0.68, 0.72], 1.0);
    let cinema_velvet = color([0.48, 0.14, 0.15], 1.0);
    let warm_globe = color([1.0, 0.86, 0.54], 1.0);
    let led_clean = color([0.95, 0.98, 1.0], 1.0);

    // -------------------------------------------------------------------------
    // 1. BOULEVARD COBBLE ROADWAY, LIMESTONE CURB, SIDEWALK & PLINTH
    // -------------------------------------------------------------------------
    batch.surface_box(
        Vec3::new(1.0, -0.25, 2.2),
        Vec3::new(26.0, 0.50, 18.0),
        limestone_base,
        Surface::TowerDressedStone,
    );
    // Wet granite cobblestone Rue de Seine roadway (z = +3.9..+10.5)
    batch.surface_box(
        Vec3::new(1.0, 0.02, 7.2),
        Vec3::new(25.2, 0.05, 6.6),
        cobble_wet,
        Surface::ParkSetts,
    );
    // Raised Parisian sidewalk & stone curb (z = -0.1..+3.9)
    batch.surface_box(
        Vec3::new(1.0, 0.06, 1.90),
        Vec3::new(25.2, 0.12, 4.0),
        sidewalk_stone,
        Surface::Terrazzo,
    );
    batch.surface_box(
        Vec3::new(1.0, 0.08, 3.88),
        Vec3::new(25.2, 0.16, 0.20),
        limestone_trim,
        Surface::TowerDressedStone,
    );

    // Cast-iron brass-capped curb bollards extending cleanly along the entire wet Parisian boulevard!
    for bx in [
        -10.4_f32, -7.6, -4.8, -2.0, 0.8, 3.6, 6.2, 11.4, 14.2, 17.0, 19.8,
    ] {
        batch.surface_box(
            Vec3::new(bx, 0.50, 3.62),
            Vec3::new(0.11, 0.78, 0.11),
            iron_dark,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(bx, 0.91, 3.62),
            Vec3::new(0.13, 0.08, 0.13),
            brass_warm,
            Surface::Sheet,
        );
    }

    // Cast-iron recessed storm drain grate along the wet granite gutter + patinated copper downspout
    batch.surface_box(
        Vec3::new(-4.15, 0.075, 4.18),
        Vec3::new(0.72, 0.04, 0.42),
        iron_dark,
        Surface::Sheet,
    );
    // `v34` Lived-in damp fallen autumn plane-tree leaves clustered organically along the wet curb gutter!
    for li in 0..28usize {
        let seed = li as f32 * 1.618_034;
        let lx = -9.4 + (li as f32 / 27.0) * 16.8 + (seed * 3.1).sin() * 0.42;
        let lz = 3.98 + ((seed * 2.3).cos().abs()) * 0.48;
        let leaf_col = if li % 3 == 0 {
            color([0.48, 0.24, 0.10], 1.0)
        } else if li % 3 == 1 {
            color([0.62, 0.36, 0.13], 1.0)
        } else {
            color([0.36, 0.21, 0.11], 1.0)
        };
        batch.surface_oriented_box(
            Vec3::new(lx, 0.062, lz),
            Vec3::new(
                0.11 + (seed.sin().abs()) * 0.05,
                0.008,
                0.085 + (seed.cos().abs()) * 0.04,
            ),
            Quat::from_rotation_y(seed * 2.7),
            leaf_col,
            Surface::LeafLitter,
        );
    }
    batch.surface_box(
        Vec3::new(-8.22, 5.20, 0.14),
        Vec3::new(0.10, 10.2, 0.10),
        color([0.32, 0.50, 0.44], 1.0),
        Surface::Sheet,
    );

    // Four Parisian cast-iron double-globe Réverbère streetlamps receding down the boulevard!
    for lx in [-6.8_f32, 5.4, 13.6, 19.8] {
        batch.surface_box(
            Vec3::new(lx, 0.38, 3.46),
            Vec3::new(0.28, 0.52, 0.28),
            iron_dark,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(lx, 2.35, 3.46),
            Vec3::new(0.11, 3.85, 0.11),
            iron_dark,
            Surface::Sheet,
        );
        // Crossbar & dual warm glowing globes
        batch.surface_box(
            Vec3::new(lx, 4.18, 3.46),
            Vec3::new(0.86, 0.07, 0.07),
            iron_dark,
            Surface::Sheet,
        );
        for gx in [lx - 0.36, lx + 0.36] {
            bulbs.box_at(
                Vec3::new(gx, 4.38, 3.46),
                Vec3::new(0.28, 0.30, 0.28),
                warm_globe,
            );
        }
        lights.push((Vec3::new(lx, 4.25, 3.65), 1_350_000.0, [1.0, 0.78, 0.44]));
    }

    // Outdoor Parisian café marble bistro tables with brass rims, hurricane candle lanterns,
    // curated porcelain tableware, naturally angled chairs (aligned to seated diners at `-5.60`!),
    // potted ficus/citrus greenery, vintage Menu du Jour chalkboard easel, and parked bicycle!
    for (ti, &tx) in [-5.6_f32, -3.7].iter().enumerate() {
        batch.surface_box(
            Vec3::new(tx, 0.44, 1.85),
            Vec3::new(0.08, 0.72, 0.08),
            iron_dark,
            Surface::Sheet,
        );
        // Weighted cast-iron bistro pedestal foot
        batch.surface_box(
            Vec3::new(tx, 0.145, 1.85),
            Vec3::new(0.38, 0.04, 0.38),
            iron_dark,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(tx, 0.82, 1.85),
            Vec3::new(0.74, 0.055, 0.74),
            brass_warm,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(tx, 0.835, 1.85),
            Vec3::new(0.68, 0.04, 0.68),
            limestone_trim,
            Surface::Terrazzo,
        );
        // Brass hurricane lantern base & rim framing the warm glowing tabletop candle votive
        batch.surface_box(
            Vec3::new(tx + 0.04, 0.865, 1.86),
            Vec3::new(0.095, 0.022, 0.095),
            brass_warm,
            Surface::Sheet,
        );
        bulbs.box_at(
            Vec3::new(tx + 0.04, 0.92, 1.86),
            Vec3::new(0.052, 0.085, 0.052),
            warm_globe,
        );
        // Table 0 (`-5.60`) hosts seated diners Elena & Julien (`yaw = ±FRAC_PI_2`); Table 1 (`-3.70`)
        // features naturally angled chairs (`±0.16 rad`) for lived-in Parisian sidewalk ergonomics!
        let (yaw_w, yaw_e) = if ti == 0 {
            (FRAC_PI_2, -FRAC_PI_2)
        } else {
            (FRAC_PI_2 + 0.17, -FRAC_PI_2 - 0.14)
        };
        add_glb(
            &mut batch,
            "kits/models/home-activity-dining-chair.glb",
            Vec3::new(tx - 0.54, 0.128, 1.85),
            yaw_w,
            0.88,
        );
        add_glb(
            &mut batch,
            "kits/models/home-activity-dining-chair.glb",
            Vec3::new(tx + 0.54, 0.128, 1.85),
            yaw_e,
            0.88,
        );
        if ti == 0 {
            // Occupied candlelit dinner setting: plates, linen napkins, espresso mugs & Bordeaux bottle
            for &(px, pz) in &[(tx - 0.19, 1.85_f32), (tx + 0.19, 1.85)] {
                batch.surface_box(
                    Vec3::new(px, 0.858, pz + 0.13),
                    Vec3::new(0.14, 0.008, 0.09),
                    color([0.94, 0.92, 0.86], 1.0),
                    Surface::CinemaCloth,
                );
                add_sku_glb(
                    &mut batch,
                    "kits/models/breakfast_plate.glb",
                    Vec3::new(px, 0.855, pz - 0.01),
                    0.18,
                    0.56,
                );
            }
            add_sku_glb(
                &mut batch,
                "kits/models/pottery-mug-celadon.glb",
                Vec3::new(tx - 0.16, 0.855, 2.04),
                0.45,
                0.56,
            );
            add_sku_glb(
                &mut batch,
                "kits/models/pottery-mug-ochre.glb",
                Vec3::new(tx + 0.18, 0.855, 1.66),
                -0.60,
                0.56,
            );
            add_sku_glb(
                &mut batch,
                "kits/models/sku_archetypes/wine_bottle.glb",
                Vec3::new(tx - 0.08, 0.855, 1.69),
                0.35,
                0.82,
            );
        } else {
            // Unoccupied café table: water carafe, espresso cup, and a cinema monograph
            add_sku_glb(
                &mut batch,
                "kits/models/service-carafe.glb",
                Vec3::new(tx - 0.14, 0.855, 1.74),
                0.52,
                0.72,
            );
            add_sku_glb(
                &mut batch,
                "kits/models/pottery-mug-indigo.glb",
                Vec3::new(tx + 0.16, 0.855, 1.98),
                -0.35,
                0.58,
            );
            add_sku_glb(
                &mut batch,
                "kits/models/pottery-display64-book-form.glb",
                Vec3::new(tx - 0.15, 0.855, 2.00),
                0.88,
                0.76,
            );
        }
    }

    // Lush potted greenery framing the Salle Lumière portico & Konbini storefront + Parisian bicycle!
    for &(px, pz, sc) in &[(-7.92_f32, 0.88_f32, 0.90_f32), (-2.04, 0.88, 0.86)] {
        add_sku_glb(
            &mut batch,
            "kits/models/houseplant-ficus.glb",
            Vec3::new(px, 0.128, pz),
            0.4 * px,
            sc,
        );
    }
    add_sku_glb(
        &mut batch,
        "kits/models/houseplant-orange.glb",
        Vec3::new(4.92, 0.128, 0.90),
        -0.55,
        1.32,
    );
    add_sku_glb(
        &mut batch,
        "kits/models/bicycle_parked.glb",
        Vec3::new(-7.62, 0.128, 3.12),
        1.48,
        0.96,
    );
    // Vintage Parisian Chalkboard *Menu du Jour* A-Frame Easel beside the café entrance
    batch.surface_oriented_box(
        Vec3::new(-2.68, 0.56, 1.74),
        Vec3::new(0.62, 0.88, 0.05),
        Quat::from_rotation_y(-0.26) * Quat::from_rotation_x(-0.14),
        cedar_dark,
        Surface::LivingParquet,
    );
    batch.surface_oriented_box(
        Vec3::new(-2.62, 0.56, 1.56),
        Vec3::new(0.60, 0.86, 0.04),
        Quat::from_rotation_y(-0.26) * Quat::from_rotation_x(0.16),
        cedar_dark,
        Surface::LivingParquet,
    );
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-2.70, 0.62, 1.78),
        Quat::from_rotation_y(-0.26) * Quat::from_rotation_x(-0.14),
        0.54,
        0.64,
        SignStyle::EnamelShopfront {
            bg: [26, 30, 32],
            ink: [244, 236, 212],
        },
        [
            "BISTRO LUMIERE  -  MENU DU JOUR",
            "ESPRESSO 3E | BRIOCHE | BORDEAUX",
        ],
    ));

    // 34 Individual Glowing 2400 K Edison Marquee Bulbs lining the Salle Lumiere 35mm canopy soffit!
    for i in 0..17usize {
        let bx = -7.08 + i as f32 * 0.265;
        bulbs.box_at(
            Vec3::new(bx, 3.04, 1.06),
            Vec3::new(0.055, 0.065, 0.055),
            warm_globe,
        );
        bulbs.box_at(
            Vec3::new(bx, 3.12, 0.38),
            Vec3::new(0.055, 0.065, 0.055),
            warm_globe,
        );
    }
    lights.push((Vec3::new(-4.95, 2.85, 0.88), 920_000.0, [1.0, 0.70, 0.34]));

    // Dark-iron recessed backlit poster vitrine frames flanking the Salle Lumiere cinema portico!
    for &px in &[-7.42_f32, -2.52] {
        batch.surface_box(
            Vec3::new(px, 1.72, 0.18),
            Vec3::new(1.06, 1.44, 0.12),
            iron_dark,
            Surface::Sheet,
        );
    }

    // -------------------------------------------------------------------------
    // 2. GROUND FLOOR: WALK-IN L3 `72/28` KONBINI (`x = -2.0..+5.0`, `z = 0.0..-6.4`)
    //    + ARTHOUSE 35MM CINEMA PORTICO (`x = -8.2..-2.0`, `z = 0.0..-5.8`)
    // -------------------------------------------------------------------------
    // Continuous Konbini cream terrazzo sales floor (`72%`, `z = 0.0..-4.65`) & rear cold-room floor (`28%`, `z = -4.65..-6.4`)
    batch.surface_box(
        Vec3::new(1.50, 0.08, -3.20),
        Vec3::new(7.20, 0.14, 6.50),
        konbini_floor,
        Surface::Terrazzo,
    );
    // Cinema velvet foyer floor (`x = -8.2..-2.0`)
    batch.surface_box(
        Vec3::new(-5.10, 0.08, -2.90),
        Vec3::new(6.20, 0.14, 5.90),
        cinema_velvet,
        Surface::CinemaCloth,
    );

    // Structural ground-floor stone piers framing the glazed storefronts (so Konbini interior is clearly visible!)
    for px in [-8.05_f32, -5.20, -2.10, 1.45, 4.95] {
        batch.surface_box(
            Vec3::new(px, h_g * 0.5, -0.05),
            Vec3::new(0.42, h_g, 0.44),
            limestone,
            Surface::TowerDressedStone,
        );
        // Molded stone pier capital
        batch.surface_box(
            Vec3::new(px, h_g - 0.16, 0.02),
            Vec3::new(0.54, 0.24, 0.54),
            limestone_trim,
            Surface::TowerDressedStone,
        );
    }
    // Storefront stallriser knee-wall (low `0.52m` dark slate plinth beneath Konbini window bays)
    batch.surface_box(
        Vec3::new(3.20, 0.34, -0.05),
        Vec3::new(3.20, 0.46, 0.24),
        iron_dark,
        Surface::Slate,
    );
    // Recessed bronze entrance lintel & transom bar across both storefronts (`y = 3.10..4.20`)
    batch.surface_box(
        Vec3::new(-1.55, 3.65, -0.04),
        Vec3::new(13.45, 1.12, 0.46),
        iron_dark,
        Surface::Slate,
    );
    // Projecting Parisian burgundy canvas awning roof above Salle Lumiere café (`z = 0.0..+1.16`)
    // supporting the live XPBD fluttering cloth valence at `z = +1.15, y = 2.98`!
    batch.surface_oriented_box(
        Vec3::new(-4.95, 3.16, 0.56),
        Vec3::new(4.48, 0.07, 1.24),
        Quat::from_rotation_x(0.28),
        cinema_velvet,
        Surface::CinemaCloth,
    );
    for ax in [-7.12_f32, -2.78] {
        batch.surface_box(
            Vec3::new(ax, 3.00, 0.56),
            Vec3::new(0.05, 0.05, 1.18),
            iron_dark,
            Surface::Sheet,
        );
    }
    // Crisp illuminated ground-floor signage (`SALLE LUMIERE` + `KONBINI 24H`)
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-5.10, 3.58, 0.24),
        Quat::IDENTITY,
        5.20,
        0.74,
        SignStyle::IlluminatedCellar,
        [
            "SALLE LUMIERE  -  35MM ARTHOUSE",
            "TONIGHT 20:15 - LES QUATRE CENTS COUPS (V.O.)",
        ],
    ));
    batch.add_sign(DiegeticSign::new(
        Vec3::new(1.48, 3.58, 0.24),
        Quat::IDENTITY,
        6.10,
        0.74,
        SignStyle::EnamelShopfront {
            bg: [18, 62, 46],
            ink: [246, 236, 206],
        },
        [
            "KONBINI 24H  -  MARCHE & CELLAR",
            "LIVE 120-SKU VIRTUAL ATLAS | +4C COOLERS",
        ],
    ));

    // Cinema lobby interior: velvet backdrop, vintage ticket desk, backlit poster frame
    batch.surface_box(
        Vec3::new(-5.10, 1.95, -5.65),
        Vec3::new(6.20, 3.90, 0.28),
        color([0.34, 0.13, 0.14], 1.0),
        Surface::UpperLimewash,
    );
    batch.surface_box(
        Vec3::new(-8.08, 1.95, -2.90),
        Vec3::new(0.28, 3.90, 5.80),
        limestone,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(-2.12, 1.95, -3.10),
        Vec3::new(0.26, 3.90, 6.20),
        limestone_trim,
        Surface::UpperLimewash,
    );
    batch.surface_box(
        Vec3::new(-5.10, 0.56, -2.45),
        Vec3::new(2.10, 1.04, 0.82),
        oak_warm,
        Surface::Oak,
    );
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-5.10, 2.20, -5.45),
        Quat::IDENTITY,
        3.2,
        1.10,
        SignStyle::BrushedBrass,
        [
            "CINEMA LUMIERE - BOX-IN-BOX NC-14",
            "ELASTOMERIC ISOLATION OVER METRO LINE 2",
        ],
    ));

    // Konbini right wall (`x = +5.02`), rear cold-room back wall (`z = -6.35`), and ceiling (`y = 3.85`)
    batch.surface_box(
        Vec3::new(5.02, 1.95, -3.20),
        Vec3::new(0.28, 3.90, 6.50),
        limestone_trim,
        Surface::UpperLimewash,
    );
    batch.surface_box(
        Vec3::new(1.50, 1.95, -6.38),
        Vec3::new(7.20, 3.90, 0.28),
        cooler_frame,
        Surface::ClinicalPlaster,
    );
    // Konbini ceiling with recessed LED troffer light bars (`y = 3.85`, open during isometric cutaway!)
    if archviz {
        batch.surface_box(
            Vec3::new(-1.55, 3.94, -3.20),
            Vec3::new(13.45, 0.24, 6.50),
            color([0.90, 0.90, 0.88], 1.0),
            Surface::UpperLimewash,
        );
        for &lx in &[-0.65_f32, 1.50, 3.65] {
            for &lz in &[-1.35_f32, -3.25] {
                bulbs.box_at(
                    Vec3::new(lx, 3.80, lz),
                    Vec3::new(1.35, 0.04, 0.26),
                    led_clean,
                );
            }
        }
        // Brushed steel HVAC supply diffusers in ceiling
        for hx in [0.42_f32, 2.58] {
            batch.surface_box(
                Vec3::new(hx, 3.81, -2.25),
                Vec3::new(0.48, 0.05, 0.48),
                cooler_frame,
                Surface::Sheet,
            );
        }
    }

    // -------------------------------------------------------------------------
    // 3. WALK-IN L3 `72/28` KONBINI INTERIOR FIXTURES:
    //    - 4x Illuminated Clear Glass-Door `+4°C` Rear-Loaded Beverage Coolers (`z = -4.65`)
    //    - 3x Double-Sided Stocked Grocery Gondolas (`x = -0.35, +1.55, +3.45`)
    //    - Checkout POS + `>= 60°C` Pastry Case + Tier-1 `Forma` Tasting Counter
    // -------------------------------------------------------------------------
    // Rear `72/28` insulated bulkhead framing the 4 glowing `+4°C` walk-in beverage bays (`z = -4.65`)
    batch.surface_box(
        Vec3::new(1.50, 3.18, -4.65),
        Vec3::new(6.95, 1.38, 0.30),
        color([0.16, 0.22, 0.26], 1.0),
        Surface::Slate,
    );
    // Cool glowing white back panel inside the `+4°C` walk-in cold chamber (`z = -5.48`)
    bulbs.box_at(
        Vec3::new(1.65, 1.48, -5.45),
        Vec3::new(5.80, 2.25, 0.08),
        cooler_white,
    );
    // Side walls & brushed aluminum vertical mullions dividing the 4 glass beverage cooler doors
    for mx in [-1.35_f32, 0.15, 1.65, 3.15, 4.65] {
        batch.surface_box(
            Vec3::new(mx, 1.35, -4.62),
            Vec3::new(0.10, 2.45, 0.24),
            cooler_frame,
            Surface::Sheet,
        );
        // Cooler door chrome handle right beside each mullion
        if mx < 4.5 {
            batch.surface_box(
                Vec3::new(mx + 0.16, 1.32, -4.46),
                Vec3::new(0.035, 0.56, 0.04),
                brass_warm,
                Surface::Sheet,
            );
        }
    }
    // 5 illuminated wire-glass beverage shelves inside all 4 cooler bays (`z = -5.02`)
    for tier in 0..5 {
        let sy = 0.44 + tier as f32 * 0.42;
        batch.surface_box(
            Vec3::new(1.65, sy, -5.02),
            Vec3::new(5.85, 0.035, 0.56),
            cooler_frame,
            Surface::Sheet,
        );
    }
    batch.add_sign(DiegeticSign::new(
        Vec3::new(1.65, 3.06, -4.48),
        Quat::IDENTITY,
        5.4,
        0.52,
        if port_shock {
            SignStyle::EnamelShopfront {
                bg: [116, 22, 20],
                ink: [255, 232, 184],
            }
        } else {
            SignStyle::EnamelShopfront {
                bg: [18, 44, 72],
                ink: [232, 246, 255],
            }
        },
        if port_shock {
            [
                "PORT BLOCKADE SHOCK [F5]  |  IMPORTS DEPLETED",
                "IMPORTED WINE, COFFEE & SPICES OUT OF STOCK - DOMESTIC BAKERY OK",
            ]
        } else {
            [
                "+4C REAR-LOADED COLD VAULT  |  72/28 KONBINI [F5: SHOCK]",
                "CHILLED CRAFT BEVERAGES - DAIRY - SAKE - COLD BREW (120/120 SKUS)",
            ]
        },
    ));

    // 3 double-sided satin walnut/parquet retail gondolas (`x = +0.65, +2.25, +3.85`)
    // with brushed-brass shelf price rails & readable aisle category headers!
    let aisle_headers = [
        ("AISLE 1 - BAKERY & PANTRY", "DOMESTIC MILL & ARTISAN TINS"),
        ("AISLE 2 - ROASTERY & SPICES", "SINGLE-ORIGIN COFFEE & TEAS"),
        ("AISLE 3 - CELLAR & PROVISIONS", "REGIONAL CIDER & BORDEAUX"),
    ];
    for (gi, &gx) in [0.65_f32, 2.25, 3.85].iter().enumerate() {
        // Central charcoal steel spine & weighted plinth
        batch.surface_box(
            Vec3::new(gx, 0.22, -2.45),
            Vec3::new(0.76, 0.20, 2.45),
            iron_dark,
            Surface::Slate,
        );
        batch.surface_box(
            Vec3::new(gx, 1.05, -2.45),
            Vec3::new(0.06, 1.66, 2.38),
            iron_dark,
            Surface::Sheet,
        );
        // Smooth satin parquet endcap header frame & top cap (eliminates coarse stretched Oak planks!)
        batch.surface_box(
            Vec3::new(gx, 1.05, -1.22),
            Vec3::new(0.78, 1.68, 0.06),
            oak_warm,
            Surface::LivingParquet,
        );
        batch.surface_box(
            Vec3::new(gx, 1.92, -2.45),
            Vec3::new(0.80, 0.08, 2.48),
            oak_warm,
            Surface::LivingParquet,
        );
        // Brushed-brass front endcap category header plaque
        let (h_top, h_sub) = aisle_headers[gi];
        batch.add_sign(DiegeticSign::new(
            Vec3::new(gx, 1.74, -1.18),
            Quat::IDENTITY,
            0.70,
            0.22,
            SignStyle::BrushedBrass,
            [h_top, h_sub],
        ));
        // 4 double-sided display shelves (`y = 0.46, 0.82, 1.18, 1.54`) with brushed-brass front rails!
        for tier in 0..4 {
            let sy = 0.46 + tier as f32 * 0.36;
            batch.surface_box(
                Vec3::new(gx, sy, -2.45),
                Vec3::new(0.72, 0.032, 2.36),
                color([0.85, 0.81, 0.73], 1.0),
                Surface::LivingParquet,
            );
            for side in [-1.0_f32, 1.0] {
                batch.surface_box(
                    Vec3::new(gx + side * 0.355, sy + 0.020, -2.45),
                    Vec3::new(0.012, 0.016, 2.34),
                    brass_warm,
                    Surface::Sheet,
                );
            }
        }
    }

    // West-side Checkout POS Counter, `>= 60°C` Heated Brioche Case & Espresso Bar (`x = -1.38`)
    batch.surface_box(
        Vec3::new(-1.38, 0.56, -2.15),
        Vec3::new(0.82, 0.96, 2.85),
        oak_warm,
        Surface::LivingParquet,
    );
    batch.surface_box(
        Vec3::new(-1.38, 0.14, -2.15),
        Vec3::new(0.84, 0.08, 2.88),
        brass_warm,
        Surface::Sheet,
    );
    batch.surface_box(
        Vec3::new(-1.38, 1.06, -2.15),
        Vec3::new(0.88, 0.06, 2.92),
        limestone_trim,
        Surface::Terrazzo,
    );
    // Warm glowing `>= 60°C` pastry & laminated brioche display case (`z = -1.20`)
    batch.surface_box(
        Vec3::new(-1.32, 1.28, -1.20),
        Vec3::new(0.56, 0.38, 0.72),
        color([0.86, 0.93, 0.96], 1.0),
        Surface::FacadeGlass,
    );
    bulbs.box_at(
        Vec3::new(-1.32, 1.43, -1.20),
        Vec3::new(0.46, 0.04, 0.60),
        warm_globe,
    );
    for bz in [-1.36_f32, -1.20, -1.04] {
        batch.surface_box(
            Vec3::new(-1.32, 1.15, bz),
            Vec3::new(0.18, 0.10, 0.12),
            color([0.85, 0.56, 0.22], 1.0),
            Surface::UpperLimewash,
        );
    }

    // Real Furnished Checkout POS Equipment (`y = 1.09`): POS cash register, espresso machine,
    // stoneware mugs, ceramic pastry bowl, kraft shopping bag & Tier-1 tasting bar items!
    add_sku_glb(
        &mut batch,
        "kits/models/gallery-register.glb",
        Vec3::new(-1.30, 1.087, -2.02),
        FRAC_PI_2,
        1.0,
    );
    add_sku_glb(
        &mut batch,
        "kits/models/coffee_machine.glb",
        Vec3::new(-1.42, 1.09, -2.86),
        FRAC_PI_2,
        1.08,
    );
    add_sku_glb(
        &mut batch,
        "kits/models/pottery-mug-celadon.glb",
        Vec3::new(-1.14, 1.09, -2.68),
        0.35,
        0.66,
    );
    add_sku_glb(
        &mut batch,
        "kits/models/pottery-mug-indigo.glb",
        Vec3::new(-1.14, 1.09, -2.50),
        -0.45,
        0.66,
    );
    add_sku_glb(
        &mut batch,
        "kits/models/pottery-bowl-ochre.glb",
        Vec3::new(-1.24, 1.09, -1.68),
        0.22,
        0.78,
    );
    // Crisp kraft paper carry bag waiting beside POS checkout
    batch.surface_box(
        Vec3::new(-1.14, 1.21, -2.28),
        Vec3::new(0.14, 0.24, 0.18),
        color([0.74, 0.59, 0.40], 1.0),
        Surface::UpperLimewash,
    );
    // Curated tasting bar bottles (respecting `--port-shock`!)
    if !port_shock {
        add_sku_glb(
            &mut batch,
            "kits/models/sku_archetypes/coffee_tin.glb",
            Vec3::new(-1.20, 1.09, -3.22),
            FRAC_PI_2 + 0.18,
            0.94,
        );
        add_sku_glb(
            &mut batch,
            "kits/models/sku_archetypes/spice_jar.glb",
            Vec3::new(-1.42, 1.09, -3.28),
            FRAC_PI_2 - 0.12,
            0.94,
        );
    }

    // Curated Multi-Height Feature Vignettes on top of all 3 Gondola Caps (`y = 1.96`):
    // Wooden produce display crates, cookbook stacks, ceramic bowls & grouped specialty SKUs
    // (replaces awkward isolated floating bottles; respects `--port-shock` on imported items!)
    for (gi, &gx) in [0.65_f32, 2.25, 3.85].iter().enumerate() {
        // Domestic wooden produce display crate anchors each gondola cap
        add_sku_glb(
            &mut batch,
            "kits/models/market162-produce-crate.glb",
            Vec3::new(gx, 1.96, -1.62),
            if gi == 1 { 0.08 } else { -0.06 },
            0.80,
        );
        // Report 54 Phase 1 Offline 6-DoF Settled Hand-Packed Goods tumbling organically inside
        // each wooden display crate (`0.000 ms` live frame cost, textured PBR Surface!)
        let crate_items: Vec<SettlingPropInput> = (0..7u32)
            .map(|k| SettlingPropInput {
                id: (gi as u32) * 31 + k + 1,
                pos: [
                    -0.11 + (k % 3) as f32 * 0.10,
                    0.16 + (k / 3) as f32 * 0.08,
                    -0.08 + ((k / 2) % 2) as f32 * 0.12,
                ],
                half_extents: match gi {
                    0 => [0.044, 0.040, 0.044], // Orchard apples & citrus
                    1 => [0.048, 0.052, 0.036], // Roasted coffee pouches & spice tins
                    _ => [0.062, 0.036, 0.042], // Artisan wrapped sourdough & butter blocks
                },
                yaw_rad: (gi as f32) * 0.7 + (k as f32) * 0.53,
                mass_kg: 0.42,
            })
            .collect();
        let (settled_goods, _) =
            settle_crate_goods([-0.19, 0.09, -0.14], [0.19, 0.34, 0.14], &crate_items, 55);
        for (k, (inp, pose)) in crate_items.iter().zip(settled_goods.iter()).enumerate() {
            let (item_col, item_surf) = match gi {
                0 => (
                    if k.is_multiple_of(2) {
                        color([0.78, 0.22, 0.16], 1.0)
                    } else {
                        color([0.86, 0.58, 0.18], 1.0)
                    },
                    Surface::UpperLimewash,
                ),
                1 => (
                    if k.is_multiple_of(2) {
                        color([0.24, 0.36, 0.26], 1.0)
                    } else {
                        color([0.62, 0.38, 0.18], 1.0)
                    },
                    Surface::CinemaCloth,
                ),
                _ => (
                    if k.is_multiple_of(2) {
                        color([0.84, 0.68, 0.44], 1.0)
                    } else {
                        color([0.92, 0.86, 0.70], 1.0)
                    },
                    Surface::UpperLimewash,
                ),
            };
            batch.surface_oriented_box(
                Vec3::new(gx + pose.pos[0], 1.96 + pose.pos[1], -1.62 + pose.pos[2]),
                Vec3::new(
                    inp.half_extents[0] * 2.0,
                    inp.half_extents[1] * 2.0,
                    inp.half_extents[2] * 2.0,
                ),
                Quat::from_xyzw(
                    pose.rot_xyzw[0],
                    pose.rot_xyzw[1],
                    pose.rot_xyzw[2],
                    pose.rot_xyzw[3],
                ),
                item_col,
                item_surf,
            );
        }
        // Domestic ceramic bowl & cookbook pairing in middle vignette
        add_sku_glb(
            &mut batch,
            if gi == 0 {
                "kits/models/pottery-bowl-celadon.glb"
            } else {
                "kits/models/pottery-jug-ochre.glb"
            },
            Vec3::new(gx - 0.12, 1.96, -2.38),
            0.35 + gi as f32 * 0.4,
            0.84,
        );
        add_sku_glb(
            &mut batch,
            "kits/models/pottery-display64-book-form.glb",
            Vec3::new(gx + 0.16, 1.96, -2.35),
            -0.25 + gi as f32 * 0.2,
            0.92,
        );
        // Rear vignette: domestic cast-iron cookware OR imported cellar wine/coffee duo
        add_sku_glb(
            &mut batch,
            "kits/models/sku_archetypes/retail_box_book.glb",
            Vec3::new(gx - 0.10, 1.96, -3.05),
            0.18,
            0.96,
        );
        if !port_shock {
            let (imp_a, imp_b) = match gi {
                0 => (
                    "kits/models/sku_archetypes/coffee_tin.glb",
                    "kits/models/sku_archetypes/spice_jar.glb",
                ),
                1 => (
                    "kits/models/sku_archetypes/coffee_tin.glb",
                    "kits/models/sku_archetypes/whisky_decanter.glb",
                ),
                _ => (
                    "kits/models/sku_archetypes/wine_bottle.glb",
                    "kits/models/sku_archetypes/whisky_decanter.glb",
                ),
            };
            add_sku_glb(
                &mut batch,
                imp_a,
                Vec3::new(gx + 0.14, 1.96, -3.00),
                0.30,
                0.94,
            );
            add_sku_glb(
                &mut batch,
                imp_b,
                Vec3::new(gx + 0.02, 1.96, -3.26),
                -0.22,
                0.94,
            );
        }
    }

    // Note (`v34`): The former 3-rectangle blocky shopkeeper stand-in has been completely retired
    // and replaced by a real rigged 23-joint 1K-PBR HM08 character (`Mei23J`) spawned in
    // `spawn_rue_de_seine_extras` directly behind the live XPBD Linen Chef Apron!

    // -------------------------------------------------------------------------
    // 4. UPPER 1859 HAUSSMANN FACADE (`y = 4.2..15.4m`, ONLY when NOT pure interior-focus cutaway)
    //    True vertical taper: Entresol (2.5m) -> Etage Noble (3.6m) + Filigree Balcony -> 3rd (3.2m) -> Zinc Mansard
    // -------------------------------------------------------------------------
    if archviz && !interior_focus {
        let upper_h = y_cornice - y_ent;
        // Main upper limestone facade block (`x = -8.2..+5.1`, `z = -0.15..-6.35`)
        batch.surface_box(
            Vec3::new(-1.55, y_ent + upper_h * 0.5, -3.25),
            Vec3::new(13.35, upper_h, 6.20),
            limestone,
            Surface::TowerDressedStone,
        );

        // Horizontal ashlar stone rustication stringcourses & projecting carved cornices!
        for &(cy, ch, depth) in &[
            (y_ent + 0.08, 0.24, 0.42),
            (y_noble + 0.04, 0.30, 0.82), // Etage Noble projecting balcony slab!
            (y_3rd + 0.06, 0.26, 0.46),
            (y_cornice + 0.08, 0.36, 0.68), // Crown dentil cornice
        ] {
            batch.surface_box(
                Vec3::new(-1.55, cy, depth * 0.5 - 0.14),
                Vec3::new(13.55, ch, depth),
                limestone_trim,
                Surface::TowerDressedStone,
            );
        }

        // Carved stone corbel brackets under the continuous *Étage Noble* balcony!
        let bay_xs = [-6.65_f32, -4.10, -1.55, 1.00, 3.55];
        for &bx in &bay_xs {
            for dx in [-0.72_f32, 0.72] {
                batch.surface_box(
                    Vec3::new(bx + dx, y_noble - 0.26, 0.22),
                    Vec3::new(0.20, 0.38, 0.44),
                    limestone_trim,
                    Surface::TowerDressedStone,
                );
            }
        }

        // Continuous dark wrought-iron filigree balustrade along *Étage Noble* (`y = y_noble + 0.20..+1.16`)
        batch.surface_box(
            Vec3::new(-1.55, y_noble + 1.14, 0.58),
            Vec3::new(13.40, 0.06, 0.07),
            iron_dark,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(-1.55, y_noble + 0.24, 0.58),
            Vec3::new(13.40, 0.05, 0.06),
            iron_dark,
            Surface::Sheet,
        );
        // Side returns of balcony railing
        for sx in [-8.22_f32, 5.12] {
            batch.surface_box(
                Vec3::new(sx, y_noble + 0.69, 0.28),
                Vec3::new(0.06, 0.94, 0.62),
                iron_dark,
                Surface::Sheet,
            );
        }
        // Dense vertical wrought-iron filigree pickets
        let mut rx = -8.0_f32;
        while rx <= 4.95 {
            batch.surface_box(
                Vec3::new(rx, y_noble + 0.69, 0.58),
                Vec3::new(0.032, 0.90, 0.032),
                iron_dark,
                Surface::Sheet,
            );
            rx += 0.24;
        }

        // Window limestone surrounds & louvered Parisian sage-green shutters around all 15 upper bays!
        let floor_specs = [
            (y_ent + 1.30, 1.65_f32, false),  // Entresol (compact 2.5m story)
            (y_noble + 1.82, 2.58_f32, true), // Etage Noble (tall French doors + sage shutters!)
            (y_3rd + 1.56, 2.05_f32, true),   // 3rd floor (tapering height + shutters)
        ];
        for (wy, wh, has_shutters) in floor_specs {
            for &bx in &bay_xs {
                // Carved stone sill & lintel pediment
                batch.surface_box(
                    Vec3::new(bx, wy - wh * 0.5 - 0.08, -0.04),
                    Vec3::new(1.52, 0.14, 0.24),
                    limestone_trim,
                    Surface::TowerDressedStone,
                );
                batch.surface_box(
                    Vec3::new(bx, wy + wh * 0.5 + 0.10, -0.02),
                    Vec3::new(1.62, 0.18, 0.28),
                    limestone_trim,
                    Surface::TowerDressedStone,
                );
                if has_shutters {
                    for side in [-1.0_f32, 1.0] {
                        batch.surface_box(
                            Vec3::new(bx + side * 0.88, wy, -0.06),
                            Vec3::new(0.36, wh, 0.07),
                            shutter_sage,
                            Surface::Oak,
                        );
                    }
                }
            }
        }

        // 45° Standing-Seam Zinc Mansard Roof + Slate Dormers (`y = y_cornice..y_cornice + 2.3m`)
        batch.surface_oriented_box(
            Vec3::new(-1.55, y_cornice + 1.15, -0.58),
            Vec3::new(13.20, 2.55, 0.24),
            Quat::from_rotation_x(-0.48),
            zinc_roof,
            Surface::Slate,
        );
        batch.surface_box(
            Vec3::new(-1.55, y_cornice + 2.25, -3.55),
            Vec3::new(13.20, 0.28, 5.20),
            zinc_roof,
            Surface::Slate,
        );
        for &dx in &[-4.10_f32, -1.55, 1.00, 3.55] {
            batch.surface_box(
                Vec3::new(dx, y_cornice + 1.08, -0.45),
                Vec3::new(1.15, 1.38, 0.95),
                zinc_roof,
                Surface::Slate,
            );
            batch.surface_box(
                Vec3::new(dx, y_cornice + 1.82, -0.42),
                Vec3::new(1.26, 0.16, 1.05),
                limestone_trim,
                Surface::TowerDressedStone,
            );
        }

        // ---------------------------------------------------------------------
        // 5. JAPANESE *SHASEN SEIGEN* MACHIYA TIMBER-GLASS CONTRAST WING (`x = +5.25..+8.95`)
        // ---------------------------------------------------------------------
        batch.surface_box(
            Vec3::new(7.10, 3.85, -3.10),
            Vec3::new(3.65, 7.70, 5.80),
            cedar_dark,
            Surface::Oak,
        );
        // Sun-slant stepped upper *Shasen Seigen* setback (`y = 7.70..11.20`, recessed back by 1.2m!)
        batch.surface_box(
            Vec3::new(7.10, 9.45, -3.70),
            Vec3::new(3.55, 3.50, 4.60),
            color([0.32, 0.26, 0.21], 1.0),
            Surface::Oak,
        );
        // Horizontal warm cedar balcony louvers across Machiya stories
        for my in [3.65_f32, 6.85, 9.80] {
            let mz = if my > 8.0 { -1.25 } else { -0.02 };
            batch.surface_box(
                Vec3::new(7.10, my, mz),
                Vec3::new(3.76, 0.24, 0.44),
                oak_warm,
                Surface::Oak,
            );
        }
        // Vertical timber fins framing Machiya ground storefront
        for mx in [5.45_f32, 6.55, 7.65, 8.75] {
            batch.surface_box(
                Vec3::new(mx, 1.90, -0.10),
                Vec3::new(0.14, 3.60, 0.26),
                oak_warm,
                Surface::Oak,
            );
        }
    }

    // -------------------------------------------------------------------------
    // 6. EAST SIDEWALK NFPA 130 DEEP-BORE `METRO LINE 2` HEADHOUSE + `TVS-N` SHAFT
    // -------------------------------------------------------------------------
    // Glazed descending escalator headhouse (`x = +7.2..+11.2`, `z = +0.9..+3.1`)
    batch.surface_box(
        Vec3::new(9.20, 0.56, 2.95),
        Vec3::new(4.10, 0.90, 0.18),
        iron_dark,
        Surface::Slate,
    );
    batch.surface_box(
        Vec3::new(9.20, 0.56, 1.05),
        Vec3::new(4.10, 0.90, 0.18),
        iron_dark,
        Surface::Slate,
    );
    // Steel portal ribs & cantilevered glass transit canopy
    for mx in [7.25_f32, 9.20, 11.15] {
        batch.surface_box(
            Vec3::new(mx, 1.68, 2.95),
            Vec3::new(0.12, 3.12, 0.14),
            iron_dark,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(mx, 1.68, 1.05),
            Vec3::new(0.12, 3.12, 0.14),
            iron_dark,
            Surface::Sheet,
        );
    }
    batch.surface_box(
        Vec3::new(9.20, 3.22, 2.00),
        Vec3::new(4.35, 0.16, 2.25),
        color([0.24, 0.34, 0.44], 1.0),
        Surface::FacadeGlass,
    );
    // Descending metallic escalator steps into the deep-bore concourse
    for step in 0..7 {
        let sx = 7.75 + step as f32 * 0.44;
        let sy = 0.06 - step as f32 * 0.10;
        batch.surface_box(
            Vec3::new(sx, sy, 2.00),
            Vec3::new(0.42, 0.12, 1.55),
            cooler_frame,
            Surface::Sheet,
        );
    }
    batch.add_sign(DiegeticSign::new(
        Vec3::new(9.20, 2.74, 3.04),
        Quat::IDENTITY,
        3.95,
        0.58,
        SignStyle::EnamelShopfront {
            bg: [18, 48, 96],
            ink: [248, 224, 132],
        },
        [
            "METRO LINE 2 -> AIRPORT T1 GATE B1",
            "NFPA 130 | 9.2M STAIRS | NEXT TRAIN 2 MIN",
        ],
    ));

    // NFPA 130 Louvered Tunnel Ventilation Shaft (`TVS-N`) Monolith (`x = +10.2, z = -2.2`)
    batch.surface_box(
        Vec3::new(10.35, 2.40, -2.20),
        Vec3::new(2.20, 4.80, 2.40),
        limestone_base,
        Surface::TowerDressedStone,
    );
    for ly in [1.45_f32, 2.05, 2.65, 3.25, 3.85] {
        batch.surface_box(
            Vec3::new(10.35, ly, -0.96),
            Vec3::new(1.75, 0.22, 0.14),
            iron_dark,
            Surface::Sheet,
        );
    }
    batch.add_sign(DiegeticSign::new(
        Vec3::new(10.35, 4.38, -0.94),
        Quat::IDENTITY,
        1.70,
        0.38,
        SignStyle::BrushedBrass,
        ["TVS-N  VENT SHAFT", "NFPA 130 SMOKE EXHAUST"],
    ));

    // Warm interior + storefront illumination calibrated for rich AgX nocturnal chiaroscuro!
    lights.push((
        Vec3::new(1.50, 3.25, -1.65),
        1_150_000.0,
        [0.98, 0.94, 0.88],
    ));
    lights.push((Vec3::new(1.65, 2.95, -3.95), 1_250_000.0, [0.86, 0.94, 1.0]));
    lights.push((Vec3::new(-1.05, 2.85, -2.20), 850_000.0, [1.0, 0.84, 0.62]));
    lights.push((Vec3::new(-5.10, 2.95, -2.05), 820_000.0, [1.0, 0.74, 0.50]));
    lights.push((Vec3::new(9.20, 2.85, 2.00), 760_000.0, [0.82, 0.92, 1.0]));

    (batch, bulbs, lights)
}

/// Spawn the `v30` GPU-powered extras parented under `root`:
/// 1. **1,100+ Stocked Retail SKUs in 1 SINGLE GPU Draw Call (`SkuAtlasBatch`)** synced live to
///    `KonbiniLiveShelfState` (`virtual_atlas_120_mask_lo/hi`).
/// 2. **18 Live `ParallaxCityFacadeMaterial` Ray-Box Upper Apartment & Machiya Windows** using
///    exact `BuildingGenomeId::matched_parallax_room_palette()` RGBAs (`0` pop, Schlick Fresnel!).
/// 3. **2 Live Deterministic XPBD Soft-Body Cloth Meshes (`ClothSimPlugin`)**:
///    - Striped Café Awning Valence billowing gently above the *Salle Lumière* sidewalk bistro
///    - Wearable Artisan Linen Chef Apron draped over the Konbini shopkeeper with capsule clearance!
#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_rue_de_seine_extras(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    parallax_mats: &mut Assets<ParallaxCityFacadeMaterial>,
    wet_mats: Option<&mut Assets<PatchyWetnessMaterial>>,
    weath_mats: Option<&mut Assets<FacadeWeatheringMaterial>>,
    anim_graphs: Option<&mut Assets<AnimationGraph>>,
    base_world_y: f32,
    root: Entity,
    archviz: bool,
    interior_focus: bool,
    shelf_state: &KonbiniLiveShelfState,
) {
    // 0. `v33` REPORT 48 2048×2048 MEGASCANS PBR WET BOULEVARD, HAUSSMANN LIMESTONE,
    //    BACKLIT 35MM FRENCH NEW WAVE POSTER VITRINES & FULL HORIZON CLOSURE!
    if !interior_focus {
        if let Some(w_mats) = wet_mats {
            let cobble_wet_mat = load_patchy_wet_pbr_material(
                asset_server,
                w_mats,
                "cinema-parisian-cobblestone",
                Color::srgb(0.84, 0.82, 0.80),
                0.92,
                0.54,
                0.34,
                Vec3::new(0.95, 0.62, 0.30),
                0.18,
            );
            let flagstone_wet_mat = load_patchy_wet_pbr_material(
                asset_server,
                w_mats,
                "cinema-parisian-flagstone",
                Color::srgb(0.86, 0.84, 0.80),
                0.84,
                0.58,
                0.38,
                Vec3::new(0.95, 0.68, 0.36),
                0.14,
            );
            // `v39` Seamless Boulevard Continuation (`190 m` unbroken wet Parisian cobblestone roadway
            // & twin North/South granite sidewalks — eliminates `x = -11 m` small map-box drop-off!)
            commands.spawn((
                Name::new("ParisianWetCobblestoneStreet2K"),
                Mesh3d(meshes.add(build_tiled_ground_mesh(
                    Vec3::new(5.0, 0.052, 9.60),
                    192.0,
                    11.6,
                    2.6,
                ))),
                MeshMaterial3d(cobble_wet_mat),
                Transform::IDENTITY,
                ChildOf(root),
            ));
            commands.spawn((
                Name::new("ParisianWetFlagstoneSidewalk2K"),
                Mesh3d(meshes.add(build_tiled_ground_mesh(
                    Vec3::new(5.0, 0.128, 1.90),
                    192.0,
                    4.05,
                    2.4,
                ))),
                MeshMaterial3d(flagstone_wet_mat.clone()),
                Transform::IDENTITY,
                ChildOf(root),
            ));
            commands.spawn((
                Name::new("ParisianSouthBoulevardSidewalk2K"),
                Mesh3d(meshes.add(build_tiled_ground_mesh(
                    Vec3::new(5.0, 0.128, 16.95),
                    192.0,
                    3.60,
                    2.4,
                ))),
                MeshMaterial3d(flagstone_wet_mat),
                Transform::IDENTITY,
                ChildOf(root),
            ));
        }

        // Backlit 1959 *Les Quatre Cents Coups* & 1962 *Cléo de 5 à 7* 35mm Cinema Lithograph Vitrines!
        let poster_mesh = meshes.add(Rectangle::new(0.94, 1.32));
        for &(px, asset_rel) in &[
            (
                -7.42_f32,
                "kits/cinema_posters/poster-quatre-cents-coups.ktx2",
            ),
            (-2.52_f32, "kits/cinema_posters/poster-cleo-5-a-7.ktx2"),
        ] {
            let tex: Handle<Image> = asset_server.load(asset_rel);
            let poster_mat = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(tex.clone()),
                emissive: LinearRgba::rgb(1.45, 1.32, 1.15),
                emissive_texture: Some(tex),
                perceptual_roughness: 0.16,
                reflectance: 0.18,
                ..default()
            });
            commands.spawn((
                Name::new("BacklitCinemaPosterVitrine"),
                Mesh3d(poster_mesh.clone()),
                MeshMaterial3d(poster_mat),
                Transform::from_xyz(px, 1.72, 0.25),
                bevy::light::NotShadowCaster,
                ChildOf(root),
            ));
        }

        // `v34` Anti-Immaculate Weathered 2K Megascans Lutetian Ashlar Limestone Facade,
        // Street-Level Splashback Masonry Piers, TVS-N Monolith & East Horizon Closure Blocks!
        if archviz {
            let main_facade_mesh =
                meshes.add(build_tiled_box_mesh(Vec3::new(13.38, 9.35, 6.24), 3.4));
            let east_block_mesh = meshes.add(build_tiled_box_mesh(Vec3::new(12.2, 13.8, 6.4), 3.4));
            let return_block_mesh =
                meshes.add(build_tiled_box_mesh(Vec3::new(4.2, 14.2, 18.6), 3.4));
            let pier_mesh = meshes.add(build_tiled_box_mesh(Vec3::new(0.42, 4.08, 0.48), 2.4));
            let tvs_monolith_mesh =
                meshes.add(build_tiled_box_mesh(Vec3::new(2.24, 4.82, 2.44), 2.6));

            if let Some(f_mats) = weath_mats {
                let limestone_weath = load_weathered_facade_pbr_material(
                    asset_server,
                    f_mats,
                    "cinema-haussmann-limestone",
                    Color::srgb(0.95, 0.91, 0.84),
                    false,
                    base_world_y + 0.13,
                    1.55,
                    0.82,
                    0.70,
                    0.62,
                    Vec3::new(0.40, 0.37, 0.33),
                    13.5,
                    Vec3::new(0.92, 0.85, 0.74),
                    0.42,
                    0.18,
                );
                // Crisp weathered 2K ashlar skin on main Haussmann facade (`z = -0.145`, behind windows at `-0.09`)
                commands.spawn((
                    Name::new("HaussmannLimestoneFacade2K"),
                    Mesh3d(main_facade_mesh),
                    MeshMaterial3d(limestone_weath.clone()),
                    Transform::from_xyz(-1.55, 8.85, -3.26),
                    ChildOf(root),
                ));
                // Ground-floor eye-level weathered stone shopfront piers (`y = 0.13..4.21 m`) showing
                // authentic Parisian sidewalk rain splashback dirt-skirts right beside pedestrians
                // (positioned cleanly clear of both backlit cinema poster vitrines!).
                for (pi, &px) in [-8.30_f32, -1.78, 5.10].iter().enumerate() {
                    commands.spawn((
                        Name::new(format!("HaussmannGroundPierWeathered2K_{}", pi + 1)),
                        Mesh3d(pier_mesh.clone()),
                        MeshMaterial3d(limestone_weath.clone()),
                        Transform::from_xyz(px, 2.17, 0.02),
                        ChildOf(root),
                    ));
                }
                // Weathered 2K limestone skin over NFPA 130 `TVS-N` stone monolith
                commands.spawn((
                    Name::new("TvsVentMonolithWeathered2K"),
                    Mesh3d(tvs_monolith_mesh),
                    MeshMaterial3d(limestone_weath.clone()),
                    Transform::from_xyz(10.35, 2.40, -2.20),
                    ChildOf(root),
                ));
                // Receding East Haussmann Boulevard Block (`x = +11.8..+23.8`) + Crossing Return Facade
                commands.spawn((
                    Name::new("HaussmannRecedingBoulevardEast2K"),
                    Mesh3d(east_block_mesh),
                    MeshMaterial3d(limestone_weath.clone()),
                    Transform::from_xyz(17.7, 6.90, -3.30),
                    ChildOf(root),
                ));
                commands.spawn((
                    Name::new("HaussmannCrossingReturnBlock2K"),
                    Mesh3d(return_block_mesh),
                    MeshMaterial3d(limestone_weath.clone()),
                    Transform::from_xyz(25.2, 7.10, 3.20),
                    ChildOf(root),
                ));
                // `v39` Seamless West Haussmann Continuation (`x = -12..-86 m`), Opposite South
                // Boulevard Blocks (`z = +21.8 m`, cleanly behind `PARIS_RAIL`), & Distant Parisian
                // Mansard Skyline (`±170 m`) — completely eliminates small-box city drop-off!
                let west_cont_mesh =
                    meshes.add(build_tiled_box_mesh(Vec3::new(68.0, 14.2, 8.6), 3.4));
                let east_cont_mesh =
                    meshes.add(build_tiled_box_mesh(Vec3::new(64.0, 13.8, 8.6), 3.4));
                let south_opp_mesh =
                    meshes.add(build_tiled_box_mesh(Vec3::new(152.0, 13.6, 8.8), 3.4));
                let far_skyline_mesh =
                    meshes.add(build_tiled_box_mesh(Vec3::new(260.0, 18.5, 16.0), 4.2));
                commands.spawn((
                    Name::new("HaussmannWestBoulevardContinuation2K"),
                    Mesh3d(west_cont_mesh),
                    MeshMaterial3d(limestone_weath.clone()),
                    Transform::from_xyz(-44.6, 7.10, -4.10),
                    ChildOf(root),
                ));
                commands.spawn((
                    Name::new("HaussmannEastFarContinuation2K"),
                    Mesh3d(east_cont_mesh),
                    MeshMaterial3d(limestone_weath.clone()),
                    Transform::from_xyz(56.0, 6.90, -4.10),
                    ChildOf(root),
                ));
                commands.spawn((
                    Name::new("HaussmannOppositeBoulevardSouth2K"),
                    Mesh3d(south_opp_mesh),
                    MeshMaterial3d(limestone_weath.clone()),
                    Transform::from_xyz(4.0, 6.80, 22.80),
                    ChildOf(root),
                ));
                for (sname, spos) in [
                    ("ParisianSkylineNorth2K", Vec3::new(0.0, 9.2, -78.0)),
                    ("ParisianSkylineWest2K", Vec3::new(-98.0, 9.2, 8.0)),
                    ("ParisianSkylineEast2K", Vec3::new(108.0, 9.2, 8.0)),
                ] {
                    let srot = if sname.contains("North") {
                        Quat::IDENTITY
                    } else {
                        Quat::from_rotation_y(FRAC_PI_2)
                    };
                    commands.spawn((
                        Name::new(sname),
                        Mesh3d(far_skyline_mesh.clone()),
                        MeshMaterial3d(limestone_weath.clone()),
                        Transform::from_translation(spos).with_rotation(srot),
                        ChildOf(root),
                    ));
                }
            } else {
                let limestone_2k = load_tiled_pbr_material(
                    asset_server,
                    materials,
                    "cinema-haussmann-limestone",
                    Color::srgb(0.96, 0.93, 0.87),
                    false,
                );
                commands.spawn((
                    Name::new("HaussmannLimestoneFacade2K"),
                    Mesh3d(main_facade_mesh),
                    MeshMaterial3d(limestone_2k.clone()),
                    Transform::from_xyz(-1.55, 8.85, -3.26),
                    ChildOf(root),
                ));
                commands.spawn((
                    Name::new("HaussmannRecedingBoulevardEast2K"),
                    Mesh3d(east_block_mesh),
                    MeshMaterial3d(limestone_2k.clone()),
                    Transform::from_xyz(17.7, 6.90, -3.30),
                    ChildOf(root),
                ));
                commands.spawn((
                    Name::new("HaussmannCrossingReturnBlock2K"),
                    Mesh3d(return_block_mesh),
                    MeshMaterial3d(limestone_2k.clone()),
                    Transform::from_xyz(25.2, 7.10, 3.20),
                    ChildOf(root),
                ));
                let west_cont_mesh =
                    meshes.add(build_tiled_box_mesh(Vec3::new(68.0, 14.2, 8.6), 3.4));
                let south_opp_mesh =
                    meshes.add(build_tiled_box_mesh(Vec3::new(152.0, 13.6, 8.8), 3.4));
                commands.spawn((
                    Name::new("HaussmannWestBoulevardContinuation2K"),
                    Mesh3d(west_cont_mesh),
                    MeshMaterial3d(limestone_2k.clone()),
                    Transform::from_xyz(-44.6, 7.10, -4.10),
                    ChildOf(root),
                ));
                commands.spawn((
                    Name::new("HaussmannOppositeBoulevardSouth2K"),
                    Mesh3d(south_opp_mesh),
                    MeshMaterial3d(limestone_2k),
                    Transform::from_xyz(4.0, 6.80, 22.80),
                    ChildOf(root),
                ));
            }

            // Warm receding parallax apartment windows along the NEW West boulevard continuation (`x = -13..-48 m`)!
            let west_pane = meshes.add(Rectangle::new(1.26, 2.25));
            let west_block = RealCityBlockSlice::canonical_rue_de_seine();
            for (wi, &wx) in [
                -13.4_f32, -16.2, -19.0, -22.2, -25.4, -29.0, -33.0, -37.5, -42.5,
            ]
            .iter()
            .enumerate()
            {
                for (fi, &wy) in [2.6_f32, 5.6, 8.8, 11.8].iter().enumerate() {
                    let sig = west_block.haussmann_res.matched_interior_signature()
                        ^ ((wi as u32 + 29) * 2654435761)
                        ^ ((fi as u32 + 11) * 374761393);
                    let pal = matched_parallax_room_palette(sig);
                    let w_mat = parallax_mats.add(ParallaxCityFacadeMaterial {
                        base: StandardMaterial {
                            base_color: Color::WHITE,
                            alpha_mode: AlphaMode::Opaque,
                            opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                            perceptual_roughness: 0.08,
                            ..default()
                        },
                        extension: ParallaxCityFacadeExt {
                            vs1: ParallaxCityFacadeParams {
                                interior_rgba: Vec4::new(pal[0], pal[1], pal[2], 0.84),
                                room_params: Vec4::new(1.65, 1.0, 0.0, 1.18),
                                sky_fresnel: Vec4::new(0.46, 0.62, 0.86, 0.06),
                            },
                        },
                    });
                    commands.spawn((
                        Mesh3d(west_pane.clone()),
                        MeshMaterial3d(w_mat),
                        Transform::from_xyz(wx, wy, 0.24),
                        ChildOf(root),
                    ));
                }
            }

            // Warm receding parallax apartment windows along the East horizon block!
            let block = RealCityBlockSlice::canonical_rue_de_seine();
            let east_pane = meshes.add(Rectangle::new(1.26, 2.25));
            for (ei, &ex) in [13.2_f32, 15.8, 18.4, 21.0].iter().enumerate() {
                for (fi, &ey) in [5.5_f32, 8.6, 11.6].iter().enumerate() {
                    let sig = block.haussmann_res.matched_interior_signature()
                        ^ ((ei as u32 + 5) * 2654435761)
                        ^ ((fi as u32 + 3) * 374761393);
                    let pal = matched_parallax_room_palette(sig);
                    let e_mat = parallax_mats.add(ParallaxCityFacadeMaterial {
                        base: StandardMaterial {
                            base_color: Color::WHITE,
                            alpha_mode: AlphaMode::Opaque,
                            opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                            perceptual_roughness: 0.08,
                            ..default()
                        },
                        extension: ParallaxCityFacadeExt {
                            vs1: ParallaxCityFacadeParams {
                                interior_rgba: Vec4::new(pal[0], pal[1], pal[2], 0.85),
                                room_params: Vec4::new(1.65, 1.0, 0.0, 1.20),
                                sky_fresnel: Vec4::new(0.46, 0.62, 0.86, 0.06),
                            },
                        },
                    });
                    commands.spawn((
                        Mesh3d(east_pane.clone()),
                        MeshMaterial3d(e_mat),
                        Transform::from_xyz(ex, ey, -0.06),
                        ChildOf(root),
                    ));
                }
            }
            // Lit Parisian apartment windows on the crossing boulevard return block (facing `-X` at `x = 23.06`)!
            for (ci, &cz) in [1.4_f32, 4.4, 7.4].iter().enumerate() {
                for (fi, &cy) in [3.2_f32, 6.4, 9.6].iter().enumerate() {
                    let sig = block.haussmann_res.matched_interior_signature()
                        ^ ((ci as u32 + 17) * 2654435761)
                        ^ ((fi as u32 + 9) * 374761393);
                    let pal = matched_parallax_room_palette(sig);
                    let c_mat = parallax_mats.add(ParallaxCityFacadeMaterial {
                        base: StandardMaterial {
                            base_color: Color::WHITE,
                            alpha_mode: AlphaMode::Opaque,
                            opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                            perceptual_roughness: 0.08,
                            ..default()
                        },
                        extension: ParallaxCityFacadeExt {
                            vs1: ParallaxCityFacadeParams {
                                interior_rgba: Vec4::new(pal[0], pal[1], pal[2], 0.82),
                                room_params: Vec4::new(1.65, 1.0, 0.0, 1.18),
                                sky_fresnel: Vec4::new(0.46, 0.62, 0.86, 0.06),
                            },
                        },
                    });
                    commands.spawn((
                        Mesh3d(east_pane.clone()),
                        MeshMaterial3d(c_mat),
                        Transform::from_xyz(23.06, cy, cz)
                            .with_rotation(Quat::from_rotation_y(-FRAC_PI_2)),
                        ChildOf(root),
                    ));
                }
            }
        }
    }

    // 1. TIER-2 SINGLE-DRAW-CALL 1,100+ SKU CATEGORY-GROUPED RETAIL PLANOGRAM BATCH
    //    Coherent merchandising bays (Gondola 0: Pantry/Bakery, Gondola 1: Roastery/Spices,
    //    Gondola 2: Cellar/Provisions) with natural `±1.2 cm` / `±0.14 rad` hand-shelved jitter
    //    and realistic `~7%` customer-shopped front-row gaps!
    let mut sku_batch = SkuAtlasBatch::with_capacity_skus(1_250);
    let mut seq = 0usize;

    for (gi, &gx) in [0.65_f32, 2.25, 3.85].iter().enumerate() {
        for side in [-1.0_f32, 1.0] {
            let base_yaw = if side < 0.0 { -FRAC_PI_2 } else { FRAC_PI_2 };
            for tier in 0..4usize {
                let sy = 0.48 + tier as f32 * 0.36;
                for depth_row in 0..2usize {
                    let rx_base = gx + side * (0.24 - depth_row as f32 * 0.11);
                    for col in 0..14usize {
                        seq += 1;
                        let h = (seq.wrapping_mul(2_654_435_761) ^ (gi * 97 + tier * 31 + col * 13))
                            as u32;
                        // Realistic ~7% customer-shopped front-row gaps (keeps back stock visible!)
                        if depth_row == 0 && h.is_multiple_of(14) {
                            continue;
                        }
                        let j_z = (((h & 255) as f32 / 255.0) - 0.5) * 0.018;
                        let j_x = ((((h >> 8) & 255) as f32 / 255.0) - 0.5) * 0.014;
                        let j_yaw = ((((h >> 16) & 255) as f32 / 255.0) - 0.5) * 0.24;
                        let rz = -1.36 - col as f32 * 0.165 + j_z;
                        let rx = rx_base + j_x;

                        // Coherent category-grouped planogram blocks (3-4 contiguous facings per brand!)
                        let brand_block = col / 3;
                        let slot = if tier < 2 {
                            // Lower domestic bakery/pantry/cider tiers (`0..60`)
                            ((gi * 20 + tier * 10 + brand_block * 2) % 60) as u8
                        } else {
                            // Upper specialty maritime-import tiers (`60..120`, visibly deplete on `--port-shock`!)
                            (60 + ((gi * 20 + (tier - 2) * 10 + brand_block * 2) % 60)) as u8
                        };
                        let shape = match (gi, tier) {
                            (0, 0 | 1) => SkuShape::BoxCarton,
                            (0, 2) => {
                                if col < 7 {
                                    SkuShape::BoxCarton
                                } else {
                                    SkuShape::CylinderCanTin
                                }
                            }
                            (0, _) => SkuShape::TallBottle,
                            (1, 0..=2) => SkuShape::CylinderCanTin,
                            (1, _) => {
                                if col < 7 {
                                    SkuShape::BoxCarton
                                } else {
                                    SkuShape::CylinderCanTin
                                }
                            }
                            (_, 0) => SkuShape::CylinderCanTin,
                            _ => SkuShape::TallBottle,
                        };
                        let size = match shape {
                            SkuShape::BoxCarton => Vec3::new(0.112, 0.225, 0.076),
                            SkuShape::CylinderCanTin => Vec3::new(0.088, 0.162, 0.088),
                            SkuShape::TallBottle => Vec3::new(0.078, 0.262, 0.078),
                            _ => Vec3::new(0.112, 0.210, 0.084),
                        };
                        sku_batch.push_if_stocked(
                            SkuPlacement {
                                base_center: Vec3::new(rx, sy, rz),
                                size,
                                yaw: base_yaw + j_yaw,
                                atlas_slot: slot,
                                shape,
                            },
                            shelf_state,
                        );
                    }
                }
            }
        }
    }

    // Populate 4 illuminated `+4°C` rear-loaded glass beverage coolers (`4 bays × 5 tiers × 2 depth rows × 11 bottles = 440` chilled SKUs!)
    for bay in 0..4usize {
        let bx0 = -1.20 + bay as f32 * 1.50;
        for tier in 0..5usize {
            let sy = 0.46 + tier as f32 * 0.42;
            for depth_row in 0..2usize {
                let rz = -4.82 - depth_row as f32 * 0.16;
                for col in 0..11usize {
                    let rx = bx0 + col as f32 * 0.115;
                    // Left 2 cooler bays = domestic dairy/sake/craft soda (`0..60`);
                    // Right 2 cooler bays = imported cold-brew/wine/spirits (`60..120`)!
                    let slot = if bay < 2 {
                        ((bay * 17 + tier * 9 + col) % 60) as u8
                    } else {
                        (60 + ((bay * 14 + tier * 9 + col) % 60)) as u8
                    };
                    let shape = if tier >= 3 {
                        SkuShape::TallBottle
                    } else {
                        SkuShape::CylinderCanTin
                    };
                    let size = if shape == SkuShape::TallBottle {
                        Vec3::new(0.074, 0.27, 0.074)
                    } else {
                        Vec3::new(0.076, 0.165, 0.076)
                    };
                    sku_batch.push_if_stocked(
                        SkuPlacement {
                            base_center: Vec3::new(rx, sy, rz),
                            size,
                            yaw: 0.0,
                            atlas_slot: slot,
                            shape,
                        },
                        shelf_state,
                    );
                }
            }
        }
    }

    if let Some(sku_mesh) = sku_batch.build_mesh() {
        let sku_mat = build_sku_atlas_material(asset_server, materials);
        commands.spawn((
            Name::new("KonbiniSingleDrawSkuAtlas1100"),
            Mesh3d(meshes.add(sku_mesh)),
            MeshMaterial3d(sku_mat),
            Transform::IDENTITY,
            ChildOf(root),
        ));
    }

    // 2. LIVE WGSL `ParallaxCityFacadeMaterial` RAY-BOX WINDOWS (Matched 1:1 to `BuildingGenomeId`!)
    if archviz && !interior_focus {
        let block = RealCityBlockSlice::canonical_rue_de_seine();
        let storey_h = CulturalStyle::HaussmannParisian.storey_heights_m();
        let y_ent = storey_h[0];
        let y_noble = y_ent + storey_h[1];
        let y_3rd = y_noble + storey_h[2];

        let bay_xs = [-6.65_f32, -4.10, -1.55, 1.00, 3.55];
        let floor_specs = [
            (y_ent + 1.30, 1.24_f32, 1.56_f32, 0u32),
            (y_noble + 1.82, 1.32_f32, 2.48_f32, 100u32),
            (y_3rd + 1.56, 1.28_f32, 1.98_f32, 200u32),
        ];

        for (wy, ww, wh, floor_salt) in floor_specs {
            let pane_mesh = meshes.add(Rectangle::new(ww, wh));
            for (bi, &bx) in bay_xs.iter().enumerate() {
                // Derive each apartment bay's room palette straight from `BuildingGenomeId`!
                let base_sig = block.haussmann_res.matched_interior_signature()
                    ^ floor_salt.wrapping_mul(2654435761)
                    ^ (bi as u32).wrapping_mul(374761393);
                let pal = matched_parallax_room_palette(base_sig);
                let occ_warmth = 0.72 + ((bi + floor_salt as usize) % 3) as f32 * 0.22;
                let mat = parallax_mats.add(ParallaxCityFacadeMaterial {
                    base: StandardMaterial {
                        base_color: Color::WHITE,
                        alpha_mode: AlphaMode::Opaque,
                        opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                        perceptual_roughness: 0.08,
                        ..default()
                    },
                    extension: ParallaxCityFacadeExt {
                        vs1: ParallaxCityFacadeParams {
                            interior_rgba: Vec4::new(pal[0], pal[1], pal[2], occ_warmth),
                            room_params: Vec4::new(1.65, 1.0, 0.0, 1.15),
                            sky_fresnel: Vec4::new(0.46, 0.62, 0.86, 0.06),
                        },
                    },
                });
                commands.spawn((
                    Mesh3d(pane_mesh.clone()),
                    MeshMaterial3d(mat),
                    Transform::from_xyz(bx, wy, -0.09),
                    ChildOf(root),
                ));
            }
        }

        // Japanese *Shasen Seigen* Machiya Shoji Parallax Windows (`mullion_style = 2.0`)
        let machiya_genome =
            BuildingGenomeId::try_pack(1, 3, CulturalStyle::EastAsianMachiya as u8, 5, 2, 1, 5, 4)
                .unwrap_or(block.haussmann_res);
        let m_pal = matched_parallax_room_palette(machiya_genome.matched_interior_signature());
        let machiya_pane = meshes.add(Rectangle::new(2.35, 1.85));
        for (mi, &(my, mz)) in [(5.25_f32, -0.14_f32), (8.85, -1.34)].iter().enumerate() {
            let m_mat = parallax_mats.add(ParallaxCityFacadeMaterial {
                base: StandardMaterial {
                    base_color: Color::WHITE,
                    alpha_mode: AlphaMode::Opaque,
                    opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                    perceptual_roughness: 0.14,
                    ..default()
                },
                extension: ParallaxCityFacadeExt {
                    vs1: ParallaxCityFacadeParams {
                        interior_rgba: Vec4::new(
                            (m_pal[0] + 0.12).min(0.95),
                            (m_pal[1] + 0.08).min(0.90),
                            m_pal[2],
                            0.92 + mi as f32 * 0.18,
                        ),
                        room_params: Vec4::new(1.45, 2.0, 0.0, 1.25),
                        sky_fresnel: Vec4::new(0.42, 0.56, 0.78, 0.05),
                    },
                },
            });
            commands.spawn((
                Mesh3d(machiya_pane.clone()),
                MeshMaterial3d(m_mat),
                Transform::from_xyz(7.10, my, mz),
                ChildOf(root),
            ));
        }
    }

    // 3. LIVE DETERMINISTIC XPBD SOFT-BODY CLOTH PILOT (`ClothSimPlugin`, Report 33)
    // 3a. Flowing Burgundy Café Awning Valence above Salle Lumiere Bistro Sidewalk
    let awning_cloth = DynamicClothPatch::new_hanging(
        14,
        6,
        4.40,
        0.58,
        Vec3::new(0.32, 0.0, 0.94),
        6.2,
        0.4,
        0.0,
        None,
    );
    spawn_cloth_patch(
        commands,
        meshes,
        materials,
        root,
        Transform::from_xyz(-4.95, 2.98, 1.15),
        awning_cloth,
        Color::srgb(0.58, 0.14, 0.16),
        0.86,
    );
    // 3b. Wearable Artisan Linen Chef Apron draped cleanly over Konbini Shopkeeper (`Mei23J`, waist `y = 0.99 m`!)
    let torso_capsule = ClothCapsuleCollider {
        p0: Vec3::new(0.0, -0.04, -0.10),
        p1: Vec3::new(0.0, -0.58, -0.10),
        radius: 0.115,
        clearance: 0.008,
    };
    let apron_cloth = DynamicClothPatch::new_hanging(
        9,
        8,
        0.31,
        0.48,
        Vec3::new(0.16, 0.0, 0.98),
        2.6,
        1.1,
        0.010,
        Some(torso_capsule),
    );
    let apron_ent = spawn_cloth_patch(
        commands,
        meshes,
        materials,
        root,
        Transform::from_xyz(-0.72, 0.96, -2.39),
        apron_cloth,
        Color::srgb(0.18, 0.24, 0.32),
        0.90,
    );
    commands.entity(apron_ent).insert(KonbiniPosApron);

    // 4. `v35` SIM-ENGINE-DRIVEN CYCLES-BAKED CAST (`SiteCastSim` — ZERO static decorative spawns!):
    //    - Konbini Clerk (`Claire`): responds live to `KonbiniLiveShelfState` & `--port-shock`!
    //    - Bistro Diners (`Elena` & `Julien`): action-grounded seated in real café chairs at evening!
    //    - Boulevard Commuter (`Marcus`): walks obstacle-free sidewalk nav-corridor (`z = 2.92`)!
    let _ = anim_graphs;
    commands.entity(root).insert(SiteCastRoot {
        site: if interior_focus {
            SiteCastSite::KonbiniInterior
        } else {
            SiteCastSite::RueDeSeine
        },
    });
}
