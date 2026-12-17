//! Stride 3 (`v28c`): Three Extreme-Biome Biopic 3D PBR Playable Setpieces (`Report 38`).
//!
//! Materializes playable architectural vignettes from the Bergson-Spinoza culinary master legend:
//! 1. `--visit glacier-cellar` — *Glacier Ice-Cellar & -2C Natural Curing Vault* (ice ribs, hanging
//!    alpine charcuterie, aged cheese wheels, cedar brine barrels, warm lantern tasting bench).
//! 2. `--visit basalt-hearth` — *Volcanic Basalt Geothermal Broth Vent & Saffron Salt-Pan Pavilion*
//!    (monolith basalt columns, 96C glowing cauldron tripod, stepped mineral salt evaporation pans).
//! 3. `--visit viceroy-vault` — *Viceroy Imperial High-Security Spice Vault & Chiaroscuro Banquet*
//!    (baroque crimson & black-ivory terrazzo treasury, brass vault cage with ajar wheel door,
//!    velvet spice reliquaries, candelit grand banquet table).

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;

use super::signage::{DiegeticSign, SignStyle};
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

/// 1. `--visit glacier-cellar`: Glacier Ice-Cellar & Natural Curing Vault (`12x9m`, `ceil_h=3.85m`).
pub(super) fn build_glacier_cellar_scene(
    archviz: bool,
) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights = Vec::new();

    let wf = 12.0_f32;
    let df = 9.0_f32;
    let hx = wf * 0.5;
    let hz = df * 0.5;
    let wall_t = 0.34_f32;
    let ceil_h = 3.85_f32;

    let glacier_ice = color([0.74, 0.90, 0.98], 1.0);
    let deep_ice = color([0.46, 0.72, 0.88], 1.0);
    let frost_stone = color([0.52, 0.57, 0.62], 1.0);
    let dark_slate = color([0.22, 0.25, 0.29], 1.0);
    let spruce_warm = color([0.46, 0.31, 0.20], 1.0);
    let spruce_dark = color([0.28, 0.19, 0.12], 1.0);
    let cheese_gold = color([0.92, 0.74, 0.28], 1.0);
    let cured_ruby = color([0.56, 0.18, 0.16], 1.0);
    let iron_forged = color([0.24, 0.26, 0.30], 1.0);
    let brass_warm = color([0.82, 0.64, 0.26], 1.0);
    let ice_glow = color([0.62, 0.88, 1.0], 1.0);
    let lantern_glow = color([1.0, 0.78, 0.38], 1.0);

    // 1. Sub-Glacial Stone Plinth & Split Floor (frosted stone curing floor + warm spruce tasting bay).
    batch.surface_box(
        Vec3::new(0.0, -0.24, 0.0),
        Vec3::new(wf + 1.0, 0.48, df + 1.0),
        frost_stone,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(-hx * 0.32, -0.02, 0.0),
        Vec3::new(wf * 0.68, 0.06, df),
        color([0.64, 0.72, 0.78], 1.0),
        Surface::Terrazzo,
    );
    batch.surface_box(
        Vec3::new(hx * 0.68, -0.02, 0.0),
        Vec3::new(wf * 0.32, 0.06, df),
        spruce_warm,
        Surface::LivingParquet,
    );

    // 2. North & West Glacial Stone + Translucent Ice Crevasse Walls; South & East cutaway-aware.
    batch.surface_box(
        Vec3::new(0.0, ceil_h * 0.5, -hz),
        Vec3::new(wf + wall_t, ceil_h, wall_t),
        deep_ice,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(-hx, ceil_h * 0.5, 0.0),
        Vec3::new(wall_t, ceil_h, df),
        frost_stone,
        Surface::TowerDressedStone,
    );
    // Faceted translucent glacial ice ribs along the north crevasse wall!
    for ix in [-4.8_f32, -2.6, -0.4, 1.8, 4.0] {
        batch.surface_box(
            Vec3::new(ix, ceil_h * 0.5, -hz + 0.30),
            Vec3::new(0.54, ceil_h - 0.16, 0.34),
            glacier_ice,
            Surface::FacadeGlass,
        );
    }
    let cut_h = if archviz { ceil_h } else { 0.54 };
    batch.surface_box(
        Vec3::new(hx, cut_h * 0.5, 0.0),
        Vec3::new(wall_t, cut_h, df),
        frost_stone,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(0.0, cut_h * 0.5, hz),
        Vec3::new(wf + wall_t, cut_h, wall_t),
        frost_stone,
        Surface::TowerDressedStone,
    );
    if !archviz {
        batch.surface_box(
            Vec3::new(hx, cut_h + 0.03, 0.0),
            Vec3::new(wall_t + 0.04, 0.06, df + 0.04),
            dark_slate,
            Surface::Slate,
        );
        batch.surface_box(
            Vec3::new(0.0, cut_h + 0.03, hz),
            Vec3::new(wf + wall_t + 0.04, 0.06, wall_t + 0.04),
            dark_slate,
            Surface::Slate,
        );
    } else {
        batch.surface_box(
            Vec3::new(0.0, ceil_h + 0.12, 0.0),
            Vec3::new(wf + 0.4, 0.24, df + 0.4),
            deep_ice,
            Surface::Slate,
        );
        for bx in [-3.8_f32, -1.2, 1.4, 3.8] {
            batch.surface_box(
                Vec3::new(bx, ceil_h - 0.18, 0.0),
                Vec3::new(0.24, 0.28, df - 0.4),
                spruce_dark,
                Surface::Oak,
            );
        }
    }

    // 3. NORTH-WEST ICE-SHELF CURING GALLERY (Glacier Pink Melt-Lotus Salt, Aged Cheese Wheels & Snow-Tea!)
    for tier in 0..3 {
        let sy = 0.78 + tier as f32 * 0.68;
        batch.surface_box(
            Vec3::new(-2.8, sy, -3.72),
            Vec3::new(4.6, 0.08, 0.68),
            glacier_ice,
            Surface::FacadeGlass,
        );
        bulbs.box_at(
            Vec3::new(-2.8, sy - 0.05, -3.96),
            Vec3::new(4.3, 0.04, 0.05),
            ice_glow,
        );
        for col in 0..4 {
            let cx = -4.5 + col as f32 * 1.12;
            let (tone, surf, sz) = match (tier + col) % 3 {
                0 => (
                    cheese_gold,
                    Surface::UpperLimewash,
                    Vec3::new(0.42, 0.22, 0.42),
                ),
                1 => (
                    color([0.96, 0.78, 0.80], 1.0),
                    Surface::FacadeGlass,
                    Vec3::new(0.32, 0.34, 0.28),
                ), // Pink melt-lotus salt crystal
                _ => (
                    color([0.84, 0.92, 0.88], 1.0),
                    Surface::Terrazzo,
                    Vec3::new(0.28, 0.38, 0.28),
                ), // 100-yr snow-tea urn
            };
            batch.surface_box(Vec3::new(cx, sy + 0.04 + sz.y * 0.5, -3.65), sz, tone, surf);
        }
    }
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-2.8, 3.12, -3.92),
        Quat::IDENTITY,
        4.6,
        0.64,
        SignStyle::EnamelShopfront {
            bg: [20, 46, 68],
            ink: [232, 246, 255],
        },
        [
            "GLACIER ICE-CELLAR - -2C NATURAL CURING VAULT",
            "MELT-LOTUS PINK SALT | 36-MO ALPINE CHEESE | SNOW-TEA",
        ],
    ));

    // 4. NORTH-EAST HANGING ALPINE CHARCUTERIE RAIL & ICE BLOCK RACK!
    batch.surface_box(
        Vec3::new(2.75, 2.55, -3.55),
        Vec3::new(4.0, 0.08, 0.08),
        iron_forged,
        Surface::Sheet,
    );
    for hx_pos in [1.15_f32, 1.95, 2.75, 3.55, 4.35] {
        // Forged iron hook + hanging cured alpine ham/elk leg!
        batch.surface_box(
            Vec3::new(hx_pos, 2.38, -3.55),
            Vec3::new(0.03, 0.30, 0.03),
            iron_forged,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(hx_pos, 1.92, -3.55),
            Vec3::new(0.24, 0.62, 0.22),
            cured_ruby,
            Surface::Oak,
        );
    }
    // Lower crystalline glacier ice harvesting plinth beneath rail
    batch.surface_box(
        Vec3::new(2.75, 0.44, -3.55),
        Vec3::new(4.1, 0.88, 0.98),
        frost_stone,
        Surface::TowerDressedStone,
    );
    for bx in [1.35_f32, 2.75, 4.15] {
        batch.surface_box(
            Vec3::new(bx, 1.06, -3.55),
            Vec3::new(0.72, 0.36, 0.56),
            glacier_ice,
            Surface::FacadeGlass,
        );
    }

    // 5. WEST WALL CEDAR BRINE-CURING BARRELS & FERMENTATION CROCKS
    for row in 0..3 {
        let bz = -1.6 + row as f32 * 1.45;
        batch.surface_box(
            Vec3::new(-4.95, 0.44, bz),
            Vec3::new(0.76, 0.86, 0.76),
            spruce_warm,
            Surface::Oak,
        );
        // Twin iron barrel hoops
        for hy in [0.22_f32, 0.66] {
            batch.surface_box(
                Vec3::new(-4.95, hy, bz),
                Vec3::new(0.80, 0.05, 0.80),
                iron_forged,
                Surface::Sheet,
            );
        }
    }
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-5.60, 2.30, 0.20),
        Quat::from_rotation_y(FRAC_PI_2),
        2.9,
        0.92,
        SignStyle::Chalkboard,
        [
            "SUB-ZERO BRINE & CURING LEDGER",
            "BARREL 01: GLACIER KELP MISO - 24 MO",
            "BARREL 02: ALPINE JUNIPER CURE - -2.4C",
        ],
    ));

    // 6. CENTRAL ICE-AND-GRANITE BUTCHERY & CHEESE TEMPERING BLOCK
    batch.surface_box(
        Vec3::new(-0.55, 0.46, -0.35),
        Vec3::new(3.2, 0.92, 1.38),
        frost_stone,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(-0.55, 0.96, -0.35),
        Vec3::new(3.32, 0.09, 1.48),
        glacier_ice,
        Surface::FacadeGlass,
    );
    // Aged cheese wheel wedge + glacier-quenched cleaver + warm copper lantern!
    batch.surface_box(
        Vec3::new(-1.35, 1.12, -0.35),
        Vec3::new(0.46, 0.22, 0.46),
        cheese_gold,
        Surface::UpperLimewash,
    );
    batch.surface_box(
        Vec3::new(-0.35, 1.05, -0.35),
        Vec3::new(0.42, 0.04, 0.22),
        color([0.84, 0.88, 0.94], 1.0),
        Surface::Sheet,
    );
    batch.surface_box(
        Vec3::new(0.55, 1.18, -0.35),
        Vec3::new(0.24, 0.34, 0.24),
        brass_warm,
        Surface::Sheet,
    );
    bulbs.box_at(
        Vec3::new(0.55, 1.20, -0.35),
        Vec3::new(0.16, 0.20, 0.16),
        lantern_glow,
    );

    // 7. SOUTH-EAST WARM OIL-LANTERN TASTING NOOK (Warm Amber vs Glacial Cyan Contrast!)
    add_glb(
        &mut batch,
        "kits/models/home-activity-rug-madder-kilim.glb",
        Vec3::new(2.75, 0.03, 1.95),
        0.0,
        1.35,
    );
    add_glb(
        &mut batch,
        "kits/models/home-activity-trestle-table.glb",
        Vec3::new(2.75, 0.02, 1.95),
        0.0,
        1.0,
    );
    for &(cx, cz, yaw) in &[
        (2.35_f32, 1.15_f32, 0.0_f32),
        (3.15, 1.15, 0.0),
        (2.35, 2.75, PI),
        (3.15, 2.75, PI),
    ] {
        add_glb(
            &mut batch,
            "kits/models/home-activity-dining-chair.glb",
            Vec3::new(cx, 0.02, cz),
            yaw,
            0.96,
        );
    }
    add_glb(
        &mut batch,
        "kits/models/service-carafe.glb",
        Vec3::new(2.75, 0.78, 1.95),
        0.4,
        1.0,
    );
    bulbs.box_at(
        Vec3::new(2.35, 0.94, 1.95),
        Vec3::new(0.14, 0.18, 0.14),
        lantern_glow,
    );

    // Cool glacial uplights on north ice wall + warm amber pool over central lantern & tasting nook (`v44`)!
    lights.push((Vec3::new(-2.80, 2.80, -2.55), 500_000.0, [0.62, 0.86, 1.0]));
    lights.push((Vec3::new(2.75, 2.80, -2.45), 460_000.0, [0.70, 0.88, 1.0]));
    lights.push((Vec3::new(0.25, 2.45, -0.30), 580_000.0, [1.0, 0.82, 0.54]));
    lights.push((Vec3::new(2.75, 2.70, 2.00), 620_000.0, [1.0, 0.78, 0.46]));

    (batch, bulbs, lights)
}

/// 2. `--visit basalt-hearth`: Volcanic Basalt Geothermal Broth Vent & Saffron Salt-Pan Pavilion (`12x9m`).
pub(super) fn build_basalt_hearth_scene(
    archviz: bool,
) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights = Vec::new();

    let wf = 12.0_f32;
    let df = 9.0_f32;
    let hx = wf * 0.5;
    let hz = df * 0.5;
    let wall_t = 0.34_f32;
    let ceil_h = 3.90_f32;

    let basalt = color([0.20, 0.20, 0.22], 1.0);
    let basalt_light = color([0.32, 0.31, 0.33], 1.0);
    let pumice_warm = color([0.48, 0.43, 0.38], 1.0);
    let copper_hood = color([0.80, 0.44, 0.24], 1.0);
    let iron_cast = color([0.16, 0.17, 0.19], 1.0);
    let terracotta = color([0.74, 0.34, 0.20], 1.0);
    let saffron_brine = color([0.86, 0.62, 0.16], 1.0);
    let thermal_teal = color([0.18, 0.60, 0.58], 1.0);
    let salt_white = color([0.94, 0.92, 0.88], 1.0);
    let magma_glow = color([1.0, 0.42, 0.10], 1.0);
    let broth_gold = color([1.0, 0.78, 0.28], 1.0);
    let chili_red = color([0.86, 0.18, 0.12], 1.0);

    // 1. Stepped Volcanic Basalt Plinth & Floor
    batch.surface_box(
        Vec3::new(0.0, -0.24, 0.0),
        Vec3::new(wf + 1.0, 0.48, df + 1.0),
        basalt,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(0.0, -0.02, 0.0),
        Vec3::new(wf, 0.06, df),
        basalt_light,
        Surface::Slate,
    );

    // 2. Columnar Basalt Monolith Walls (North & West full height; South & East cutaway-aware)
    batch.surface_box(
        Vec3::new(0.0, ceil_h * 0.5, -hz),
        Vec3::new(wf + wall_t, ceil_h, wall_t),
        basalt,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(-hx, ceil_h * 0.5, 0.0),
        Vec3::new(wall_t, ceil_h, df),
        basalt,
        Surface::TowerDressedStone,
    );
    // Stepped basalt monolith pilasters along north wall
    for (idx, cx) in [-5.1_f32, -3.5, -1.9, -0.3, 1.3, 2.9, 4.5]
        .iter()
        .enumerate()
    {
        let h_col = if archviz {
            ceil_h - 0.12
        } else {
            2.45 + (idx % 3) as f32 * 0.45
        };
        batch.surface_box(
            Vec3::new(*cx, h_col * 0.5, -hz + 0.30),
            Vec3::new(0.46, h_col, 0.36),
            basalt_light,
            Surface::TowerDressedStone,
        );
    }
    let cut_h = if archviz { ceil_h } else { 0.54 };
    batch.surface_box(
        Vec3::new(hx, cut_h * 0.5, 0.0),
        Vec3::new(wall_t, cut_h, df),
        basalt_light,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(0.0, cut_h * 0.5, hz),
        Vec3::new(wf + wall_t, cut_h, wall_t),
        basalt_light,
        Surface::TowerDressedStone,
    );
    if !archviz {
        batch.surface_box(
            Vec3::new(hx, cut_h + 0.03, 0.0),
            Vec3::new(wall_t + 0.04, 0.06, df + 0.04),
            iron_cast,
            Surface::Slate,
        );
        batch.surface_box(
            Vec3::new(0.0, cut_h + 0.03, hz),
            Vec3::new(wf + wall_t + 0.04, 0.06, wall_t + 0.04),
            iron_cast,
            Surface::Slate,
        );
    } else {
        batch.surface_box(
            Vec3::new(0.0, ceil_h + 0.12, 0.0),
            Vec3::new(wf + 0.4, 0.24, df + 0.4),
            basalt,
            Surface::Slate,
        );
        for bx in [-3.4_f32, 0.0, 3.4] {
            batch.surface_box(
                Vec3::new(bx, ceil_h - 0.16, 0.0),
                Vec3::new(0.24, 0.26, df - 0.4),
                copper_hood,
                Surface::Sheet,
            );
        }
    }

    // 3. CENTRAL GEOTHERMAL FUMAROLE PIT & 96C CAST-IRON MINERAL BROTH CAULDRON!
    batch.surface_box(
        Vec3::new(-0.35, 0.28, -0.40),
        Vec3::new(2.75, 0.56, 2.75),
        basalt,
        Surface::TowerDressedStone,
    );
    // Glowing magma-amber geothermal fissure bed
    bulbs.box_at(
        Vec3::new(-0.35, 0.58, -0.40),
        Vec3::new(1.85, 0.06, 1.85),
        magma_glow,
    );
    // Colossal Cast-Iron Caldera Broth Cauldron cradling shimmering golden stock
    batch.surface_box(
        Vec3::new(-0.35, 0.96, -0.40),
        Vec3::new(1.36, 0.68, 1.36),
        iron_cast,
        Surface::Sheet,
    );
    bulbs.box_at(
        Vec3::new(-0.35, 1.32, -0.40),
        Vec3::new(1.06, 0.05, 1.06),
        broth_gold,
    );
    // Forged Iron Gantry Legs + Hand-Tinned Copper Steam Condensation Hood Overhead!
    for &(gx, gz) in &[
        (-1.45_f32, -1.50_f32),
        (0.75, -1.50),
        (-1.45, 0.70),
        (0.75, 0.70),
    ] {
        batch.surface_box(
            Vec3::new(gx, 1.48, gz),
            Vec3::new(0.12, 2.55, 0.12),
            iron_cast,
            Surface::Sheet,
        );
    }
    batch.surface_box(
        Vec3::new(-0.35, 2.68, -0.40),
        Vec3::new(2.40, 0.26, 2.40),
        copper_hood,
        Surface::Sheet,
    );
    batch.surface_box(
        Vec3::new(-0.35, 3.12, -0.40),
        Vec3::new(0.76, 0.66, 0.76),
        copper_hood,
        Surface::Sheet,
    );

    // 4. NORTH-WEST STEPPED SAFFRON & SEA-SALT EVAPORATION TERRACE PANS!
    let pan_tints = [thermal_teal, saffron_brine, salt_white];
    for (i, &pan_tint) in pan_tints.iter().enumerate() {
        let pz = -3.35 + i as f32 * 1.45;
        let py = 0.52 - i as f32 * 0.14;
        batch.surface_box(
            Vec3::new(-4.15, py * 0.5, pz),
            Vec3::new(2.45, py, 1.24),
            pumice_warm,
            Surface::TowerDressedStone,
        );
        let surf = if i < 2 {
            Surface::PoolWater
        } else {
            Surface::UpperLimewash
        };
        batch.surface_box(
            Vec3::new(-4.15, py + 0.03, pz),
            Vec3::new(2.15, 0.05, 0.96),
            pan_tint,
            surf,
        );
    }
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-3.20, 3.05, -3.90),
        Quat::IDENTITY,
        4.4,
        0.64,
        SignStyle::EnamelShopfront {
            bg: [32, 22, 18],
            ink: [255, 212, 138],
        },
        [
            "CALDERA GEOTHERMAL HEARTH - 96C MINERAL VENT",
            "BASALT BROTH | SAFFRON SALT PANS | EMBER PEPPER",
        ],
    ));

    // 5. NORTH-EAST VOLCANIC AMPHORAE & CRIMSON EMBER-PEPPER DRYING GALLERY
    batch.surface_box(
        Vec3::new(3.15, 0.46, -3.55),
        Vec3::new(3.9, 0.92, 1.05),
        basalt,
        Surface::TowerDressedStone,
    );
    for ax in [1.75_f32, 2.55, 3.35, 4.15] {
        batch.surface_box(
            Vec3::new(ax, 1.22, -3.55),
            Vec3::new(0.42, 0.56, 0.42),
            terracotta,
            Surface::MillBrick,
        );
        batch.surface_box(
            Vec3::new(ax, 1.56, -3.55),
            Vec3::new(0.22, 0.14, 0.22),
            copper_hood,
            Surface::Sheet,
        );
    }
    // Hanging crimson volcanic ember-pepper clusters above amphora bench!
    batch.surface_box(
        Vec3::new(3.15, 2.48, -3.55),
        Vec3::new(3.7, 0.07, 0.07),
        iron_cast,
        Surface::Sheet,
    );
    for px in [1.85_f32, 2.50, 3.15, 3.80, 4.45] {
        batch.surface_box(
            Vec3::new(px, 2.15, -3.55),
            Vec3::new(0.18, 0.52, 0.18),
            chili_red,
            Surface::Brick,
        );
    }

    // 6. SOUTH-EAST GEOTHERMAL TASTING TABLE & EXTRACTION LOG
    add_glb(
        &mut batch,
        "kits/models/home-activity-trestle-table.glb",
        Vec3::new(3.10, 0.02, 1.85),
        0.0,
        1.0,
    );
    for &(cx, cz, yaw) in &[
        (2.70_f32, 1.05_f32, 0.0_f32),
        (3.50, 1.05, 0.0),
        (2.70, 2.65, PI),
        (3.50, 2.65, PI),
    ] {
        add_glb(
            &mut batch,
            "kits/models/home-activity-dining-chair.glb",
            Vec3::new(cx, 0.02, cz),
            yaw,
            0.96,
        );
    }
    for bx in [2.75_f32, 3.45] {
        batch.surface_box(
            Vec3::new(bx, 0.80, 1.85),
            Vec3::new(0.26, 0.10, 0.26),
            basalt,
            Surface::Slate,
        );
        bulbs.box_at(
            Vec3::new(bx, 0.86, 1.85),
            Vec3::new(0.17, 0.03, 0.17),
            broth_gold,
        );
    }
    add_glb(
        &mut batch,
        "kits/models/service-carafe.glb",
        Vec3::new(3.10, 0.78, 1.85),
        0.2,
        1.0,
    );
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-5.60, 2.25, 1.55),
        Quat::from_rotation_y(FRAC_PI_2),
        2.7,
        0.92,
        SignStyle::Chalkboard,
        [
            "GEOTHERMAL EXTRACTION LOG",
            "14H MINERAL REDUCTION AT 96.4C",
            "SOLAR SAFFRON BRINE HARVEST: BATCH #18",
        ],
    ));

    // Dramatic fiery volcanic uplight + warm copper hood bounce + teal mineral shimmer (`v44` balanced)!
    lights.push((Vec3::new(-0.35, 1.85, -0.40), 680_000.0, [1.0, 0.62, 0.30]));
    lights.push((Vec3::new(-3.85, 2.65, -2.10), 520_000.0, [0.76, 0.94, 0.88]));
    lights.push((Vec3::new(3.15, 2.75, -2.35), 540_000.0, [1.0, 0.76, 0.48]));
    lights.push((Vec3::new(3.10, 2.75, 1.90), 580_000.0, [1.0, 0.86, 0.62]));

    (batch, bulbs, lights)
}

/// 3. `--visit viceroy-vault`: Viceroy Imperial High-Security Spice Vault & Chiaroscuro Banquet (`12x9m`).
pub(super) fn build_viceroy_vault_scene(
    archviz: bool,
) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights = Vec::new();

    let wf = 12.0_f32;
    let df = 9.0_f32;
    let hx = wf * 0.5;
    let hz = df * 0.5;
    let wall_t = 0.34_f32;
    let ceil_h = 4.05_f32;

    let crimson_velvet = color([0.46, 0.10, 0.12], 1.0);
    let oxblood_wall = color([0.36, 0.11, 0.13], 1.0);
    let marble_ivory = color([0.88, 0.85, 0.78], 1.0);
    let marble_ebony = color([0.14, 0.14, 0.16], 1.0);
    let walnut_dark = color([0.24, 0.15, 0.10], 1.0);
    let gilded_brass = color([0.88, 0.68, 0.24], 1.0);
    let iron_vault = color([0.18, 0.19, 0.22], 1.0);
    let linen_cream = color([0.95, 0.92, 0.86], 1.0);
    let silver_cloche = color([0.84, 0.86, 0.88], 1.0);
    let saffron_gold = color([1.0, 0.82, 0.24], 1.0);
    let candle_glow = color([1.0, 0.86, 0.52], 1.0);

    // 1. Monumental Checkered Ebony-and-Ivory Marble Treasury Floor!
    batch.surface_box(
        Vec3::new(0.0, -0.24, 0.0),
        Vec3::new(wf + 1.0, 0.48, df + 1.0),
        marble_ebony,
        Surface::TowerDressedStone,
    );
    let tile_s = 1.5_f32;
    for gx in 0_usize..8 {
        for gz in 0_usize..6 {
            let cx = -hx + (gx as f32 + 0.5) * tile_s;
            let cz = -hz + (gz as f32 + 0.5) * tile_s;
            let tone = if (gx + gz).is_multiple_of(2) {
                marble_ivory
            } else {
                marble_ebony
            };
            batch.surface_box(
                Vec3::new(cx, -0.02, cz),
                Vec3::new(tile_s - 0.02, 0.06, tile_s - 0.02),
                tone,
                Surface::Terrazzo,
            );
        }
    }

    // 2. Baroque Crimson-Oxblood Treasury Walls & Gilded Pilasters (Cutaway-aware South/East)
    batch.surface_box(
        Vec3::new(0.0, ceil_h * 0.5, -hz),
        Vec3::new(wf + wall_t, ceil_h, wall_t),
        oxblood_wall,
        Surface::MillBrick,
    );
    batch.surface_box(
        Vec3::new(-hx, ceil_h * 0.5, 0.0),
        Vec3::new(wall_t, ceil_h, df),
        oxblood_wall,
        Surface::UpperLimewash,
    );
    // Classical ivory marble pilasters with gilded brass plinths & capitals
    for px in [-5.4_f32, -2.0, 2.0, 5.4] {
        batch.surface_box(
            Vec3::new(px, ceil_h * 0.5, -hz + 0.28),
            Vec3::new(0.42, ceil_h - 0.16, 0.28),
            marble_ivory,
            Surface::ResidentialLimestone,
        );
        batch.surface_box(
            Vec3::new(px, ceil_h - 0.24, -hz + 0.30),
            Vec3::new(0.54, 0.20, 0.36),
            gilded_brass,
            Surface::Sheet,
        );
    }
    let cut_h = if archviz { ceil_h } else { 0.54 };
    batch.surface_box(
        Vec3::new(hx, cut_h * 0.5, 0.0),
        Vec3::new(wall_t, cut_h, df),
        oxblood_wall,
        Surface::UpperLimewash,
    );
    batch.surface_box(
        Vec3::new(0.0, cut_h * 0.5, hz),
        Vec3::new(wf + wall_t, cut_h, wall_t),
        oxblood_wall,
        Surface::UpperLimewash,
    );
    if !archviz {
        batch.surface_box(
            Vec3::new(hx, cut_h + 0.03, 0.0),
            Vec3::new(wall_t + 0.04, 0.06, df + 0.04),
            gilded_brass,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(0.0, cut_h + 0.03, hz),
            Vec3::new(wf + wall_t + 0.04, 0.06, wall_t + 0.04),
            gilded_brass,
            Surface::Sheet,
        );
    } else {
        batch.surface_box(
            Vec3::new(0.0, ceil_h + 0.12, 0.0),
            Vec3::new(wf + 0.4, 0.24, df + 0.4),
            walnut_dark,
            Surface::Oak,
        );
        for bx in [-3.6_f32, 0.0, 3.6] {
            batch.surface_box(
                Vec3::new(bx, ceil_h - 0.18, 0.0),
                Vec3::new(0.28, 0.30, df - 0.4),
                walnut_dark,
                Surface::Oak,
            );
        }
    }

    // 3. NORTH HIGH-SECURITY GILDED SPICE VAULT CAGE + AJAR VAULT WHEEL DOOR + 3 VELVET RELIQUARIES!
    // Crimson-velvet dais inside the vault
    batch.surface_box(
        Vec3::new(0.0, 0.14, -3.35),
        Vec3::new(6.8, 0.28, 1.85),
        crimson_velvet,
        Surface::UpperLimewash,
    );
    // 3 Backlit Velvet Reliquary Pedestals (300Y Saffron Mother, Imperial Soy Amphora, Meteoric Folio)
    let relic_specs = [
        (-2.15_f32, saffron_gold, Vec3::new(0.36, 0.52, 0.36)),
        (
            0.0,
            color([0.24, 0.14, 0.10], 1.0),
            Vec3::new(0.42, 0.58, 0.42),
        ),
        (
            2.15,
            color([0.78, 0.84, 0.90], 1.0),
            Vec3::new(0.52, 0.16, 0.38),
        ),
    ];
    for (rx, tone, sz) in relic_specs {
        batch.surface_box(
            Vec3::new(rx, 0.72, -3.45),
            Vec3::new(0.76, 0.92, 0.76),
            marble_ebony,
            Surface::TowerDressedStone,
        );
        batch.surface_box(
            Vec3::new(rx, 1.20, -3.45),
            Vec3::new(0.80, 0.06, 0.80),
            gilded_brass,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(rx, 1.24 + sz.y * 0.5, -3.45),
            sz,
            tone,
            Surface::FacadeGlass,
        );
        bulbs.box_at(
            Vec3::new(rx, 1.23, -3.45),
            Vec3::new(0.58, 0.03, 0.58),
            candle_glow,
        );
    }
    // High-security gilded brass & iron vault grille bars flanking the swung-open center vault door!
    for bx in [
        -3.40_f32, -2.95, -2.50, -2.05, -1.60, 1.60, 2.05, 2.50, 2.95, 3.40,
    ] {
        batch.surface_box(
            Vec3::new(bx, 1.72, -2.35),
            Vec3::new(0.06, 3.16, 0.06),
            gilded_brass,
            Surface::Sheet,
        );
    }
    // Swung-ajar heavy steel & brass circular-wheel vault gate (heist moment!)
    batch.surface_oriented_box(
        Vec3::new(-1.12, 1.55, -1.78),
        Vec3::new(1.15, 2.82, 0.16),
        Quat::from_rotation_y(0.92),
        iron_vault,
        Surface::Sheet,
    );
    batch.surface_oriented_box(
        Vec3::new(-0.96, 1.55, -1.68),
        Vec3::new(0.56, 0.56, 0.10),
        Quat::from_rotation_y(0.92),
        gilded_brass,
        Surface::Sheet,
    );
    batch.add_sign(DiegeticSign::new(
        Vec3::new(0.0, 3.42, -2.30),
        Quat::IDENTITY,
        5.8,
        0.64,
        SignStyle::IlluminatedCellar,
        [
            "VICEROY IMPERIAL SPICE TREASURY - RESTRICTED VAULT",
            "300Y SAFFRON MOTHER | IMPERIAL SOY | METEORIC WOK FOLIO",
        ],
    ));

    // 4. CENTRAL CHIAROSCURO GRAND BANQUET TABLE (The Cook, the Thief & The Menu Theatrical Staging!)
    batch.surface_box(
        Vec3::new(0.15, 0.42, 1.25),
        Vec3::new(4.55, 0.84, 1.48),
        walnut_dark,
        Surface::Oak,
    );
    // Ivory linen banquet runner draping over the mahogany table
    batch.surface_box(
        Vec3::new(0.15, 0.86, 1.25),
        Vec3::new(4.25, 0.04, 0.78),
        linen_cream,
        Surface::UpperLimewash,
    );
    // Silver cloche serving domes + twin glowing gilded candelabra!
    for sx in [-1.25_f32, 0.15, 1.55] {
        batch.surface_box(
            Vec3::new(sx, 0.99, 1.25),
            Vec3::new(0.36, 0.22, 0.36),
            silver_cloche,
            Surface::Sheet,
        );
    }
    for cx in [-0.55_f32, 0.85] {
        batch.surface_box(
            Vec3::new(cx, 1.12, 1.25),
            Vec3::new(0.08, 0.48, 0.08),
            gilded_brass,
            Surface::Sheet,
        );
        bulbs.box_at(
            Vec3::new(cx, 1.40, 1.25),
            Vec3::new(0.28, 0.12, 0.12),
            candle_glow,
        );
    }
    for &(cx, cz, yaw) in &[
        (-1.45_f32, 0.15_f32, 0.0_f32),
        (-0.35, 0.15, 0.0),
        (0.75, 0.15, 0.0),
        (1.85, 0.15, 0.0),
        (-1.45, 2.35, PI),
        (-0.35, 2.35, PI),
        (0.75, 2.35, PI),
        (1.85, 2.35, PI),
    ] {
        add_glb(
            &mut batch,
            "kits/models/home-activity-dining-chair.glb",
            Vec3::new(cx, 0.02, cz),
            yaw,
            1.0,
        );
    }
    add_glb(
        &mut batch,
        "kits/models/service-carafe.glb",
        Vec3::new(-0.55, 0.88, 1.55),
        0.2,
        1.0,
    );
    add_glb(
        &mut batch,
        "kits/models/home-activity-bookcase.glb",
        Vec3::new(-5.25, 0.02, 0.85),
        FRAC_PI_2,
        1.12,
    );
    add_glb(
        &mut batch,
        "kits/models/home-activity-bookcase.glb",
        Vec3::new(-5.25, 0.02, -1.45),
        FRAC_PI_2,
        1.12,
    );

    batch.add_sign(DiegeticSign::new(
        Vec3::new(-5.60, 2.55, 2.35),
        Quat::from_rotation_y(FRAC_PI_2),
        2.5,
        0.84,
        SignStyle::BrushedBrass,
        [
            "BY DECREE OF THE VICEROY",
            "IMPERIAL SPICE MONOPOLY ARCHIVE",
            "AUTHORIZED GUILDMASTERS ONLY",
        ],
    ));

    // Dramatic warm golden-amber baroque chiaroscuro spotlights on vault reliquaries & banquet table (`v43`)!
    lights.push((Vec3::new(0.0, 2.95, -2.95), 580_000.0, [1.0, 0.84, 0.46]));
    lights.push((Vec3::new(-2.15, 2.65, -2.85), 460_000.0, [1.0, 0.78, 0.36]));
    lights.push((Vec3::new(2.15, 2.65, -2.85), 480_000.0, [1.0, 0.82, 0.54]));
    lights.push((Vec3::new(0.15, 2.95, 1.35), 620_000.0, [1.0, 0.86, 0.60]));

    (batch, bulbs, lights)
}

fn add_forma_sku(batch: &mut Batch, path: &'static str, pos: Vec3, yaw: f32, scale: f32) {
    batch.imported_fittings.push(ImportedFixture {
        path,
        pose: Transform::from_translation(pos)
            .with_rotation(Quat::from_rotation_y(yaw))
            .with_scale(Vec3::splat(scale)),
    });
}

/// `--visit atelier-press` / `--visit sku-emporium`:
/// Literary Artisan's Atelier (Balzac Press, Cremona Luthier, Humboldt Herbarium, Proustian Tea)
/// united with the live `Report 42` Factorized Million-SKU `Forma/Sculta` Retail & Cellar Wall (`12x9m`).
pub(super) fn build_atelier_emporium_scene(
    archviz: bool,
) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights = Vec::new();

    let wf = 12.0_f32;
    let df = 9.0_f32;
    let hx = wf * 0.5;
    let hz = df * 0.5;
    let wall_t = 0.34_f32;
    let ceil_h = 4.00_f32;

    let oak_honey = color([0.62, 0.44, 0.27], 1.0);
    let walnut_rich = color([0.28, 0.18, 0.11], 1.0);
    let plaster_ivory = color([0.88, 0.84, 0.76], 1.0);
    let library_green = color([0.16, 0.30, 0.22], 1.0);
    let iron_press = color([0.18, 0.19, 0.22], 1.0);
    let brass_warm = color([0.86, 0.68, 0.26], 1.0);
    let spruce_raw = color([0.84, 0.68, 0.44], 1.0);
    let parchment = color([0.95, 0.91, 0.82], 1.0);
    let shelf_glow = color([1.0, 0.86, 0.54], 1.0);

    // 1. Stone Plinth & Warm Herringbone Oak Floor
    batch.surface_box(
        Vec3::new(0.0, -0.24, 0.0),
        Vec3::new(wf + 1.0, 0.48, df + 1.0),
        color([0.36, 0.34, 0.32], 1.0),
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(0.0, -0.02, 0.0),
        Vec3::new(wf, 0.06, df),
        oak_honey,
        Surface::LivingParquet,
    );

    // 2. Heritage Atelier Walls (Library-Green Wainscot + Warm 1K Limewash Plaster Upper)
    batch.surface_box(
        Vec3::new(0.0, ceil_h * 0.5, -hz),
        Vec3::new(wf + wall_t, ceil_h, wall_t),
        plaster_ivory,
        Surface::UpperLimewash,
    );
    batch.surface_box(
        Vec3::new(-hx, ceil_h * 0.5, 0.0),
        Vec3::new(wall_t, ceil_h, df),
        plaster_ivory,
        Surface::UpperLimewash,
    );
    // Deep forest-green wainscot paneling along North & West walls (strictly proud by +0.04m!)
    batch.surface_box(
        Vec3::new(0.0, 0.55, -hz + 0.19),
        Vec3::new(wf - 0.1, 1.10, 0.06),
        library_green,
        Surface::Oak,
    );
    batch.surface_box(
        Vec3::new(-hx + 0.19, 0.55, 0.0),
        Vec3::new(0.06, 1.10, df - 0.1),
        library_green,
        Surface::Oak,
    );

    let cut_h = if archviz { ceil_h } else { 0.54 };
    batch.surface_box(
        Vec3::new(hx, cut_h * 0.5, 0.0),
        Vec3::new(wall_t, cut_h, df),
        plaster_ivory,
        Surface::UpperLimewash,
    );
    batch.surface_box(
        Vec3::new(0.0, cut_h * 0.5, hz),
        Vec3::new(wf + wall_t, cut_h, wall_t),
        plaster_ivory,
        Surface::UpperLimewash,
    );
    if !archviz {
        batch.surface_box(
            Vec3::new(hx, cut_h + 0.03, 0.0),
            Vec3::new(wall_t + 0.04, 0.06, df + 0.04),
            walnut_rich,
            Surface::Oak,
        );
        batch.surface_box(
            Vec3::new(0.0, cut_h + 0.03, hz),
            Vec3::new(wf + wall_t + 0.04, 0.06, wall_t + 0.04),
            walnut_rich,
            Surface::Oak,
        );
    } else {
        batch.surface_box(
            Vec3::new(0.0, ceil_h + 0.12, 0.0),
            Vec3::new(wf + 0.4, 0.24, df + 0.4),
            walnut_rich,
            Surface::Oak,
        );
        for bx in [-3.8_f32, -1.2, 1.4, 3.8] {
            batch.surface_box(
                Vec3::new(bx, ceil_h - 0.16, 0.0),
                Vec3::new(0.24, 0.28, df - 0.4),
                walnut_rich,
                Surface::Oak,
            );
        }
    }

    // 3. NORTH WALL: LIVE `Report 42` FACTORIZED MILLION-SKU EMPORIUM SHELF WALL!
    // Instantiates real watertight `Forma/Sculta` `.glb` archetypes (118 KB total library!)
    // across 3 backlit walnut retail bays = 36 distinct `ItemSkuId` retail & cellar goods!
    batch.surface_box(
        Vec3::new(0.0, 1.52, -3.96),
        Vec3::new(8.2, 3.04, 0.56),
        walnut_rich,
        Surface::Oak,
    );
    // Vertical bay dividers
    for dx in [-4.04_f32, -1.36, 1.36, 4.04] {
        batch.surface_box(
            Vec3::new(dx, 1.52, -3.72),
            Vec3::new(0.10, 2.98, 0.52),
            walnut_rich,
            Surface::Oak,
        );
    }
    const FORMA_SHELF_GLBS: [(&str, f32); 6] = [
        ("kits/models/sku_archetypes/wine_bottle.glb", 1.38),
        ("kits/models/sku_archetypes/whisky_decanter.glb", 1.42),
        ("kits/models/sku_archetypes/coffee_tin.glb", 1.65),
        ("kits/models/sku_archetypes/spice_jar.glb", 1.75),
        ("kits/models/sku_archetypes/retail_box_book.glb", 1.45),
        ("kits/models/sku_archetypes/cast_iron_skillet.glb", 1.28),
    ];
    for tier in 0..3 {
        let shelf_y = 0.78 + tier as f32 * 0.72;
        batch.surface_box(
            Vec3::new(0.0, shelf_y, -3.70),
            Vec3::new(8.02, 0.06, 0.50),
            oak_honey,
            Surface::Oak,
        );
        // Warm museum shelf cove strip lighting
        bulbs.box_at(
            Vec3::new(0.0, shelf_y + 0.62, -3.82),
            Vec3::new(7.80, 0.04, 0.05),
            shelf_glow,
        );
        // 12 live Forma/Sculta SKU instances per tier (36 live products across 3 shelves!)
        for col in 0..12 {
            let bay = col / 4;
            let in_bay = col % 4;
            let bay_x0 = -3.70 + bay as f32 * 2.68;
            let sx = bay_x0 + in_bay as f32 * 0.66;
            let (glb, scl) = FORMA_SHELF_GLBS[(tier * 5 + col) % 5];
            let yaw = ((col * 17 + tier * 31) % 7) as f32 * 0.06 - 0.18;
            add_forma_sku(
                &mut batch,
                glb,
                Vec3::new(sx, shelf_y + 0.03, -3.66),
                yaw,
                scl,
            );
        }
    }
    // Crown Emporium Directory Plaque (`IlluminatedCellar`, proud at z = -3.64)
    batch.add_sign(DiegeticSign::new(
        Vec3::new(0.0, 3.36, -3.64),
        Quat::IDENTITY,
        6.6,
        0.58,
        SignStyle::IlluminatedCellar,
        [
            "FACTORIZED MILLION-SKU EMPORIUM - 67M CATALOG",
            "BAROLO | ISLAY WHISKY | ARABICA ROAST | HEIRLOOM SPICES | FOLIOS",
        ],
    ));

    // 4. WEST BAY: BALZAC LETTERPRESS & CREMONA VIOLIN LUTHIER WORKBENCH
    batch.surface_box(
        Vec3::new(-4.55, 0.46, 0.45),
        Vec3::new(1.45, 0.92, 3.60),
        walnut_rich,
        Surface::Oak,
    );
    batch.surface_box(
        Vec3::new(-4.55, 0.94, 0.45),
        Vec3::new(1.52, 0.06, 3.68),
        oak_honey,
        Surface::Oak,
    );
    // Cast-iron Gutenberg/Balzac platen press frame (`z = -0.35`)
    batch.surface_box(
        Vec3::new(-4.55, 1.38, -0.35),
        Vec3::new(0.86, 0.82, 0.76),
        iron_press,
        Surface::Sheet,
    );
    batch.surface_box(
        Vec3::new(-4.55, 1.84, -0.35),
        Vec3::new(0.98, 0.12, 0.22),
        brass_warm,
        Surface::Sheet,
    );
    // Stacked fresh-printed broadsheet paper reams
    batch.surface_box(
        Vec3::new(-4.48, 1.07, 0.55),
        Vec3::new(0.54, 0.20, 0.42),
        parchment,
        Surface::UpperLimewash,
    );
    // Seasoned Alpine Spruce Violin Soundboard on Luthier side (`z = 1.45`)
    batch.surface_box(
        Vec3::new(-4.52, 1.01, 1.45),
        Vec3::new(0.32, 0.06, 0.62),
        spruce_raw,
        Surface::Oak,
    );
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-5.60, 2.38, 0.45),
        Quat::from_rotation_y(FRAC_PI_2),
        3.2,
        0.92,
        SignStyle::Chalkboard,
        [
            "GUILD ATELIER - BALZAC PRESS & LUTHIER",
            "EDITION #42: ILLINOIS REGIONAL CHRONICLE",
            "ALPINE SPRUCE SOUNDBOARD | AMBER VARNISH",
        ],
    ));

    // 5. EAST BAY: HUMBOLDT BOTANICAL HERBARIUM & OPEN-SHELF SEED APOTHECARY CABINET
    // Recessed green back panel (`x = 5.24`) + open oak display shelves (`x = 4.84`) so jars sit
    // completely clear in open air with zero cabinet penetration!
    batch.surface_box(
        Vec3::new(5.24, 1.02, -0.35),
        Vec3::new(0.28, 2.04, 2.88),
        library_green,
        Surface::Oak,
    );
    batch.surface_box(
        Vec3::new(4.92, 0.34, -0.35),
        Vec3::new(0.68, 0.68, 2.84),
        walnut_rich,
        Surface::Oak,
    );
    for shelf_y in [0.70_f32, 1.32] {
        batch.surface_box(
            Vec3::new(4.84, shelf_y, -0.35),
            Vec3::new(0.56, 0.06, 2.78),
            oak_honey,
            Surface::Oak,
        );
        for hz_off in [-1.15_f32, -0.35, 0.45] {
            add_forma_sku(
                &mut batch,
                "kits/models/sku_archetypes/spice_jar.glb",
                Vec3::new(4.82, shelf_y + 0.03, hz_off),
                0.2,
                1.6,
            );
        }
    }
    add_glb(
        &mut batch,
        "kits/models/houseplant-bonsai.glb",
        Vec3::new(4.85, 0.02, 2.35),
        0.4,
        1.2,
    );
    add_glb(
        &mut batch,
        "kits/models/houseplant-evergreen.glb",
        Vec3::new(-4.95, 0.02, 3.05),
        0.1,
        1.15,
    );

    // 6. SOUTH-CENTRAL PROUSTIAN TEA, MADELEINE & HERO FORMA STILL-LIFE TABLE!
    add_glb(
        &mut batch,
        "kits/models/home-activity-rug-madder-kilim.glb",
        Vec3::new(0.45, 0.03, 1.15),
        0.0,
        1.55,
    );
    batch.surface_box(
        Vec3::new(0.45, 0.42, 1.15),
        Vec3::new(3.25, 0.84, 1.38),
        walnut_rich,
        Surface::Oak,
    );
    batch.surface_box(
        Vec3::new(0.45, 0.86, 1.15),
        Vec3::new(3.05, 0.04, 0.72),
        parchment,
        Surface::UpperLimewash,
    );
    // Live Hero `Report 42` Forma/Sculta Macro Still Life right on the Atelier table!
    add_forma_sku(
        &mut batch,
        "kits/models/sku_archetypes/cast_iron_skillet.glb",
        Vec3::new(-0.62, 0.88, 1.15),
        0.35,
        1.35,
    );
    add_forma_sku(
        &mut batch,
        "kits/models/sku_archetypes/wine_bottle.glb",
        Vec3::new(-0.02, 0.88, 1.05),
        0.15,
        1.48,
    );
    add_forma_sku(
        &mut batch,
        "kits/models/sku_archetypes/whisky_decanter.glb",
        Vec3::new(0.42, 0.88, 1.18),
        -0.10,
        1.48,
    );
    add_forma_sku(
        &mut batch,
        "kits/models/sku_archetypes/coffee_tin.glb",
        Vec3::new(0.86, 0.88, 1.08),
        0.05,
        1.70,
    );
    add_forma_sku(
        &mut batch,
        "kits/models/sku_archetypes/spice_jar.glb",
        Vec3::new(1.24, 0.88, 1.24),
        -0.20,
        1.75,
    );
    add_forma_sku(
        &mut batch,
        "kits/models/sku_archetypes/retail_box_book.glb",
        Vec3::new(1.62, 0.88, 1.06),
        -0.30,
        1.60,
    );
    add_glb(
        &mut batch,
        "kits/models/service-carafe.glb",
        Vec3::new(0.18, 0.88, 1.42),
        0.2,
        1.0,
    );

    for &(cx, cz, yaw) in &[
        (-0.55_f32, 0.12_f32, 0.0_f32),
        (0.45, 0.12, 0.0),
        (1.45, 0.12, 0.0),
        (-0.55, 2.22, PI),
        (0.45, 2.22, PI),
        (1.45, 2.22, PI),
    ] {
        add_glb(
            &mut batch,
            "kits/models/home-activity-dining-chair.glb",
            Vec3::new(cx, 0.02, cz),
            yaw,
            0.98,
        );
    }

    // Warm sunlit gallery & shelf lighting (`v44`–`v46` balanced museum fill + SW reading-corner bounce: zero shadow crush!)
    lights.push((Vec3::new(0.0, 2.95, -2.55), 940_000.0, [1.0, 0.91, 0.74]));
    lights.push((Vec3::new(-3.45, 2.85, 0.45), 860_000.0, [1.0, 0.88, 0.68]));
    lights.push((Vec3::new(3.55, 2.85, 0.15), 820_000.0, [0.95, 0.96, 0.86]));
    lights.push((Vec3::new(0.45, 2.80, 1.25), 900_000.0, [1.0, 0.89, 0.70]));
    lights.push((Vec3::new(-2.40, 2.35, 2.45), 540_000.0, [1.0, 0.90, 0.74]));

    (batch, bulbs, lights)
}
