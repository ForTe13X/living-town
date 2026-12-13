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

use super::cloth_sim::{ClothCapsuleCollider, DynamicClothPatch, spawn_cloth_patch};
use super::signage::{DiegeticSign, SignStyle};
use super::sku_atlas::{SkuAtlasBatch, SkuPlacement, SkuShape, build_sku_atlas_material};
use super::surfaces::{ParallaxCityFacadeExt, ParallaxCityFacadeMaterial, ParallaxCityFacadeParams};
use super::{Batch, ImportedFixture, Surface, color};
use crate::scene_kit::fixture_catalog::grounded_prop_y;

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

    // Cast-iron brass-capped curb bollards (`-7.6..+6.8`)
    for bx in [-7.6_f32, -4.8, -2.0, 0.8, 3.6, 6.2] {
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

    // Two Parisian cast-iron double-globe streetlamps (`x = -6.8` and `x = +5.4`)
    for lx in [-6.8_f32, 5.4] {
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
            bulbs.box_at(Vec3::new(gx, 4.38, 3.46), Vec3::new(0.28, 0.30, 0.28), warm_globe);
        }
        lights.push((Vec3::new(lx, 4.25, 3.65), 1_850_000.0, [1.0, 0.84, 0.58]));
    }

    // Outdoor café bistro tables & bentwood chairs in front of Salle Lumiere (`x = -5.6, -3.7`)
    for tx in [-5.6_f32, -3.7] {
        batch.surface_box(
            Vec3::new(tx, 0.44, 1.85),
            Vec3::new(0.08, 0.72, 0.08),
            iron_dark,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(tx, 0.82, 1.85),
            Vec3::new(0.72, 0.05, 0.72),
            limestone_trim,
            Surface::Terrazzo,
        );
        add_glb(
            &mut batch,
            "kits/models/home-activity-dining-chair.glb",
            Vec3::new(tx - 0.54, 0.12, 1.85),
            FRAC_PI_2,
            0.88,
        );
        add_glb(
            &mut batch,
            "kits/models/home-activity-dining-chair.glb",
            Vec3::new(tx + 0.54, 0.12, 1.85),
            -FRAC_PI_2,
            0.88,
        );
        add_sku_glb(
            &mut batch,
            "kits/models/sku_archetypes/coffee_tin.glb",
            Vec3::new(tx - 0.12, 0.845, 1.80),
            0.3,
            0.78,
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
                bulbs.box_at(Vec3::new(lx, 3.80, lz), Vec3::new(1.35, 0.04, 0.26), led_clean);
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
        SignStyle::EnamelShopfront {
            bg: [18, 44, 72],
            ink: [232, 246, 255],
        },
        [
            "+4C REAR-LOADED COLD VAULT  |  72/28 KONBINI",
            "CHILLED CRAFT BEVERAGES - DAIRY - SAKE - COLD BREW",
        ],
    ));

    // 3 double-sided stocked grocery gondolas (`x = +0.65, +2.25, +3.85`, leaving a wide boutique POS aisle!)
    for &gx in &[0.65_f32, 2.25, 3.85] {
        // Central charcoal steel spine & warm oak base plinth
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
        // Oak endcap header frame
        batch.surface_box(
            Vec3::new(gx, 1.05, -1.22),
            Vec3::new(0.78, 1.68, 0.06),
            oak_warm,
            Surface::Oak,
        );
        batch.surface_box(
            Vec3::new(gx, 1.92, -2.45),
            Vec3::new(0.80, 0.08, 2.48),
            oak_warm,
            Surface::Oak,
        );
        // 4 double-sided display shelves (`y = 0.48, 0.84, 1.20, 1.56`)
        for tier in 0..4 {
            let sy = 0.46 + tier as f32 * 0.36;
            batch.surface_box(
                Vec3::new(gx, sy, -2.45),
                Vec3::new(0.72, 0.032, 2.36),
                color([0.84, 0.80, 0.72], 1.0),
                Surface::Oak,
            );
        }
    }

    // West-side Checkout POS Counter, `>= 60°C` Heated Brioche Case & Tier-1 `Forma` Tasting Counter (`x = -1.35`)
    batch.surface_box(
        Vec3::new(-1.38, 0.56, -2.15),
        Vec3::new(0.82, 0.96, 2.85),
        oak_warm,
        Surface::Oak,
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
    // Golden artisanal brioches inside heated case
    for bz in [-1.36_f32, -1.20, -1.04] {
        batch.surface_box(
            Vec3::new(-1.32, 1.15, bz),
            Vec3::new(0.18, 0.10, 0.12),
            color([0.85, 0.56, 0.22], 1.0),
            Surface::UpperLimewash,
        );
    }

    // 18 Hero Tier-1 `Forma/Sculta` `.glb` SKUs on the checkout tasting bar & gondola endcaps!
    let hero_glbs = [
        "kits/models/sku_archetypes/wine_bottle.glb",
        "kits/models/sku_archetypes/whisky_decanter.glb",
        "kits/models/sku_archetypes/coffee_tin.glb",
        "kits/models/sku_archetypes/spice_jar.glb",
        "kits/models/sku_archetypes/retail_box_book.glb",
        "kits/models/sku_archetypes/cast_iron_skillet.glb",
    ];
    for (i, &glb) in hero_glbs.iter().enumerate() {
        let z = -1.80 - i as f32 * 0.28;
        add_sku_glb(
            &mut batch,
            glb,
            Vec3::new(-1.30, 1.09, z),
            FRAC_PI_2,
            0.94,
        );
    }
    // Hero Tier-1 showcase rows on top of the 3 oak gondola caps (`y = 1.96`)
    for (gi, &gx) in [0.65_f32, 2.25, 3.85].iter().enumerate() {
        for k in 0..4usize {
            let z = -1.55 - k as f32 * 0.55;
            add_sku_glb(
                &mut batch,
                hero_glbs[(gi * 2 + k) % 5],
                Vec3::new(gx, 1.96, z),
                0.25 * k as f32,
                0.96,
            );
        }
    }

    // Shopkeeper Artisan Figure beside the tasting bar in the open boutique aisle (`x = -0.72, z = -2.55`)
    // so the entire billowing XPBD Linen Chef Apron is 100% visible waist-to-knee!
    batch.surface_box(
        Vec3::new(-0.72, 0.52, -2.55),
        Vec3::new(0.26, 0.80, 0.24),
        iron_dark,
        Surface::CinemaCloth,
    );
    batch.surface_box(
        Vec3::new(-0.72, 1.18, -2.55),
        Vec3::new(0.34, 0.54, 0.26),
        color([0.19, 0.29, 0.38], 1.0),
        Surface::CinemaCloth,
    );
    batch.surface_box(
        Vec3::new(-0.72, 1.58, -2.55),
        Vec3::new(0.22, 0.24, 0.22),
        color([0.84, 0.69, 0.56], 1.0),
        Surface::UpperLimewash,
    );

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
            (y_ent + 1.30, 1.65_f32, false),   // Entresol (compact 2.5m story)
            (y_noble + 1.82, 2.58_f32, true),  // Etage Noble (tall French doors + sage shutters!)
            (y_3rd + 1.56, 2.05_f32, true),    // 3rd floor (tapering height + shutters)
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

    // Warm interior + storefront illumination!
    lights.push((Vec3::new(1.50, 3.25, -1.65), 2_250_000.0, [0.98, 0.96, 0.92]));
    lights.push((Vec3::new(1.65, 2.95, -3.95), 2_150_000.0, [0.86, 0.95, 1.0]));
    lights.push((Vec3::new(-1.05, 2.85, -2.20), 1_450_000.0, [1.0, 0.88, 0.68]));
    lights.push((Vec3::new(-5.10, 2.95, -2.05), 1_350_000.0, [1.0, 0.78, 0.56]));
    lights.push((Vec3::new(9.20, 2.85, 2.00), 1_150_000.0, [0.82, 0.92, 1.0]));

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
    root: Entity,
    archviz: bool,
    interior_focus: bool,
    shelf_state: &KonbiniLiveShelfState,
) {
    // 1. TIER-2 SINGLE-DRAW-CALL 1,100+ SKU VIRTUAL ATLAS BATCH (Gondolas + +4C Beverage Coolers!)
    let mut sku_batch = SkuAtlasBatch::with_capacity_skus(1_250);
    let shapes = [
        SkuShape::BoxCarton,
        SkuShape::CylinderCanTin,
        SkuShape::TallBottle,
    ];
    let mut seq = 0usize;

    // Populate 3 double-sided grocery gondolas (`3 gondolas × 2 faces × 4 tiers × 14 facings = 336` + inner rows = `672` SKUs!)
    for &gx in &[0.65_f32, 2.25, 3.85] {
        for side in [-1.0_f32, 1.0] {
            let yaw = if side < 0.0 { -FRAC_PI_2 } else { FRAC_PI_2 };
            for tier in 0..4usize {
                let sy = 0.48 + tier as f32 * 0.36;
                for depth_row in 0..2usize {
                    let rx = gx + side * (0.24 - depth_row as f32 * 0.11);
                    for col in 0..14usize {
                        let rz = -1.36 - col as f32 * 0.165;
                        let slot = ((seq * 7 + tier * 13 + col) % 120) as u8;
                        let shape = shapes[(tier + col) % 3];
                        let size = match shape {
                            SkuShape::BoxCarton => Vec3::new(0.11, 0.22, 0.075),
                            SkuShape::CylinderCanTin => Vec3::new(0.088, 0.16, 0.088),
                            SkuShape::TallBottle => Vec3::new(0.078, 0.26, 0.078),
                        };
                        sku_batch.push_if_stocked(
                            SkuPlacement {
                                base_center: Vec3::new(rx, sy, rz),
                                size,
                                yaw,
                                atlas_slot: slot,
                                shape,
                            },
                            shelf_state,
                        );
                        seq += 1;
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
                    let slot = ((64 + bay * 14 + tier * 9 + col) % 120) as u8;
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
        let machiya_genome = BuildingGenomeId::try_pack(
            1,
            3,
            CulturalStyle::EastAsianMachiya as u8,
            5,
            2,
            1,
            5,
            4,
        )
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
    // 3b. Wearable Artisan Linen Chef Apron draped cleanly over Konbini Shopkeeper (`0` body penetrations!)
    let torso_capsule = ClothCapsuleCollider {
        p0: Vec3::new(0.0, -0.04, -0.14),
        p1: Vec3::new(0.0, -0.74, -0.14),
        radius: 0.135,
        clearance: 0.006,
    };
    let apron_cloth = DynamicClothPatch::new_hanging(
        9,
        8,
        0.44,
        0.70,
        Vec3::new(0.20, 0.0, 0.98),
        3.6,
        1.1,
        0.015,
        Some(torso_capsule),
    );
    spawn_cloth_patch(
        commands,
        meshes,
        materials,
        root,
        Transform::from_xyz(-0.72, 1.12, -2.35),
        apron_cloth,
        Color::srgb(0.95, 0.91, 0.83),
        0.88,
    );
}
