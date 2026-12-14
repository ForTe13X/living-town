//! Phase 5 (`v20`) + `v23b` Architectural De-Lego Overhaul & Alpine Castle Heritage Hotel (`Report 33`).
//!
//! Replaces all boxy/stepped block-on-block primitives with genuine curved & battered medieval masonry
//! built from arbitrary PBR `Batch::surface_face` / `surface_prism` quads plus catalog `.glb` fixtures:
//! - **12-Sided Tapered Cylindrical Drum Towers** with battered stone plinths, stringcourses,
//!   recessed arrow slits, carved corbel machicolations, and **smooth bell-cast conical slate spires**
//!   with dormer lucarnes & aged copper finials (zero stacked spire plates!).
//! - **Sloped Battered Stone Escarpments & Craggy Granite Spurs** rooting organically into the
//!   Cordillera bedrock (zero wedding-cake tiers, zero white Lego snow blocks on merlons!).
//! - **Curved Masonry Viaduct Arches** spanning the alpine gorge into a **Porte-Cochère Motor Court
//!   & Valet Parking Apron** with parked touring sedans (`street-sedan.glb`, `street-wagon.glb`),
//!   stone bollards, arrival lanterns, and bellhop luggage cart (`airport178-cart-bay.glb`).
//! - **Double-Pincer Adaptive Reuse (Fortress → Alpine Castle Heritage Hotel):**
//!   - Double-Height Ribbed-Vault Great Hall: Concierge Reception Desk, hooded tapered fireplace,
//!     circular wrought-iron wheel chandeliers, linen-dressed banquet tables & hearthside lounge.
//!   - Rock-Cut Undercroft Vaulted Alpine Thermal Spa (`L-2`): glowing turquoise mineral plunge pool
//!     (`Surface::PoolWater`), cedar sauna benches, stone rib arches & warm indirect sconces.
//!   - Keep Four-Poster Heritage Tower Suite (`L+3`): oak floors, four-poster bed, wardrobe & alpine vista.

use std::f32::consts::{FRAC_PI_2, TAU};

use super::signage::{DiegeticSign, SignStyle};
use super::{Batch, ChunkGeometry, ImportedFixture, Surface, Tint, color};
use crate::scene_kit::fixture_catalog::grounded_prop_y;
use bevy::prelude::*;
use worldgen::{ChunkCoord, citadel::CitadelPlan, regional::RegionalWorld};

/// Emit the full PBR Alpine Peak Castle Hotel Citadel once from its `owner_chunk` in `geology_v3`.
pub(super) fn emit_chunk_citadel(
    geom: &mut ChunkGeometry,
    region: &RegionalWorld,
    coord: ChunkCoord,
) {
    if !region.features().geology_v3 {
        return;
    }
    let plan = worldgen::citadel::peak_castle_for_seed(region.seed());
    if plan.owner_chunk != coord {
        return;
    }
    let origin = coord.origin();
    let local_anchor = Vec3::new(
        (plan.anchor.x - origin.x) as f32,
        plan.base_elevation_m,
        (plan.anchor.y - origin.y) as f32,
    );
    build_peak_castle(geom, &plan, local_anchor);
}

#[inline]
fn shade_tint(t: Tint, k: f32) -> Tint {
    [
        (t[0] * k).clamp(0.0, 1.0),
        (t[1] * k).clamp(0.0, 1.0),
        (t[2] * k).clamp(0.0, 1.0),
        t[3],
    ]
}

/// Smooth N-sided tapered cylinder/frustum with verified outward normals (`a0 -> a0 - da`).
#[allow(clippy::too_many_arguments)]
fn add_surface_frustum(
    batch: &mut Batch,
    base_center: Vec3,
    r_bot: f32,
    r_top: f32,
    height: f32,
    segments: usize,
    phase: f32,
    tint: Tint,
    surface: Surface,
    cap_top: bool,
) {
    let segs = segments.max(5);
    let da = TAU / segs as f32;
    let top_center = base_center + Vec3::Y * height;
    for i in 0..segs {
        let a0 = phase - i as f32 * da;
        let a1 = phase - (i + 1) as f32 * da;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let p0_b = base_center + Vec3::new(r_bot * c0, 0.0, r_bot * s0);
        let p1_b = base_center + Vec3::new(r_bot * c1, 0.0, r_bot * s1);
        let p1_t = top_center + Vec3::new(r_top * c1, 0.0, r_top * s1);
        let p0_t = top_center + Vec3::new(r_top * c0, 0.0, r_top * s0);
        // Subtle directional stone weathering across drum facets (prevents flat plastic look).
        let mid_a = 0.5 * (a0 + a1);
        let shade = 0.90 + 0.14 * (mid_a.cos() * 0.6 + mid_a.sin() * 0.4);
        batch.surface_face([p0_b, p1_b, p1_t, p0_t], shade_tint(tint, shade), surface);
        if cap_top && r_top > 0.06 {
            let mid_pt = top_center + Vec3::new(r_top * mid_a.cos(), 0.0, r_top * mid_a.sin());
            batch.surface_face([top_center, p0_t, mid_pt, p1_t], tint, surface);
        }
    }
}

/// True sloped battered rectangular escarpment (`bot_w/d` flaring wider than `top_w/d`).
#[allow(clippy::too_many_arguments)]
fn add_battered_prism(
    batch: &mut Batch,
    base_center: Vec3,
    bot_w: f32,
    bot_d: f32,
    top_w: f32,
    top_d: f32,
    height: f32,
    tint: Tint,
    surface: Surface,
) {
    let bx = bot_w * 0.5;
    let bz = bot_d * 0.5;
    let tx = top_w * 0.5;
    let tz = top_d * 0.5;
    let lower = [
        base_center + Vec3::new(-bx, 0.0, -bz),
        base_center + Vec3::new(-bx, 0.0, bz),
        base_center + Vec3::new(bx, 0.0, bz),
        base_center + Vec3::new(bx, 0.0, -bz),
    ];
    let upper = [
        base_center + Vec3::new(-tx, height, -tz),
        base_center + Vec3::new(-tx, height, tz),
        base_center + Vec3::new(tx, height, tz),
        base_center + Vec3::new(tx, height, -tz),
    ];
    batch.surface_prism(lower, upper, tint, surface);
}

/// True smooth pitched triangular stone gable pediment (zero stair-stepped blocks!).
#[allow(clippy::too_many_arguments)]
fn add_smooth_gable_along_z(
    batch: &mut Batch,
    x_center: f32,
    base_y: f32,
    z_center: f32,
    span_z: f32,
    peak_h: f32,
    thickness_x: f32,
    tint: Tint,
    surface: Surface,
) {
    let hx = thickness_x * 0.5;
    let hz = span_z * 0.5;
    // Outward -X and +X triangular faces (thin ridge cap 0.14 m so quad normals stay crisp).
    let ridge_z = 0.07;
    batch.surface_face(
        [
            Vec3::new(x_center - hx, base_y, z_center - hz),
            Vec3::new(x_center - hx, base_y, z_center + hz),
            Vec3::new(x_center - hx, base_y + peak_h, z_center + ridge_z),
            Vec3::new(x_center - hx, base_y + peak_h, z_center - ridge_z),
        ],
        tint,
        surface,
    );
    batch.surface_face(
        [
            Vec3::new(x_center + hx, base_y, z_center + hz),
            Vec3::new(x_center + hx, base_y, z_center - hz),
            Vec3::new(x_center + hx, base_y + peak_h, z_center - ridge_z),
            Vec3::new(x_center + hx, base_y + peak_h, z_center + ridge_z),
        ],
        tint,
        surface,
    );
    // Sloped coping edges connecting -X and +X faces.
    batch.surface_face(
        [
            Vec3::new(x_center - hx, base_y, z_center - hz),
            Vec3::new(x_center - hx, base_y + peak_h, z_center - ridge_z),
            Vec3::new(x_center + hx, base_y + peak_h, z_center - ridge_z),
            Vec3::new(x_center + hx, base_y, z_center - hz),
        ],
        shade_tint(tint, 1.06),
        surface,
    );
    batch.surface_face(
        [
            Vec3::new(x_center + hx, base_y, z_center + hz),
            Vec3::new(x_center + hx, base_y + peak_h, z_center + ridge_z),
            Vec3::new(x_center - hx, base_y + peak_h, z_center + ridge_z),
            Vec3::new(x_center - hx, base_y, z_center + hz),
        ],
        shade_tint(tint, 1.06),
        surface,
    );
}

/// Multi-segment pointed Gothic stone arch ring (voussoirs) spanning `span_w` along X or Z.
#[allow(clippy::too_many_arguments)]
fn add_pointed_arch_ring(
    batch: &mut Batch,
    spring_center: Vec3,
    span_w: f32,
    arch_rise: f32,
    depth: f32,
    ring_thick: f32,
    along_x: bool,
    tint: Tint,
    surface: Surface,
) {
    let half = span_w * 0.5;
    let steps = 5usize;
    for side in [-1.0_f32, 1.0] {
        for s in 0..steps {
            let t0 = s as f32 / steps as f32;
            let t1 = (s + 1) as f32 / steps as f32;
            let tm = 0.5 * (t0 + t1);
            // Smooth pointed lancet curve from spring `(side * half, 0)` to apex `(0, arch_rise)`.
            let u0 = side * half * (1.0 - t0).powf(0.85);
            let y0 = arch_rise * (t0 * (2.0 - t0)).powf(0.75);
            let u1 = side * half * (1.0 - t1).powf(0.85);
            let y1 = arch_rise * (t1 * (2.0 - t1)).powf(0.75);
            let du = u1 - u0;
            let dy = y1 - y0;
            let seg_len = du.hypot(dy) + 0.08;
            let um = 0.5 * (u0 + u1);
            let ym = 0.5 * (y0 + y1);
            let shade = 0.92 + 0.12 * tm;
            // Alternate stone voussoir depth slightly so adjacent wedges never Z-fight coplanarly
            // and read as hand-cut dressed medieval masonry.
            let seg_depth = depth
                + if s % 2 == 0 { 0.0 } else { 0.028 }
                + if side > 0.0 && s + 1 == steps {
                    0.014
                } else {
                    0.0
                };
            if along_x {
                let angle = dy.atan2(du);
                batch.surface_oriented_box(
                    spring_center + Vec3::new(um, ym, 0.0),
                    Vec3::new(seg_len, ring_thick, seg_depth),
                    Quat::from_rotation_z(angle),
                    shade_tint(tint, shade),
                    surface,
                );
            } else {
                let angle = -dy.atan2(du);
                batch.surface_oriented_box(
                    spring_center + Vec3::new(0.0, ym, um),
                    Vec3::new(seg_depth, ring_thick, seg_len),
                    Quat::from_rotation_x(angle),
                    shade_tint(tint, shade),
                    surface,
                );
            }
        }
    }
}

/// Add a grounded catalog `.glb` fixture directly to the citadel batch.
fn add_fixture(batch: &mut Batch, path: &'static str, pos: Vec3, yaw: f32, scale: f32) {
    let y = pos.y + grounded_prop_y(0.0, path) * scale;
    batch.imported_fittings.push(ImportedFixture {
        path,
        pose: Transform::from_translation(Vec3::new(pos.x, y, pos.z))
            .with_rotation(Quat::from_rotation_y(yaw))
            .with_scale(Vec3::splat(scale)),
    });
}

#[allow(clippy::too_many_lines)]
fn build_peak_castle(geom: &mut ChunkGeometry, plan: &CitadelPlan, anchor: Vec3) {
    let batch = &mut geom.foundation;
    let bulbs = &mut geom.lamp_bulbs;
    let lights = &mut geom.lamp_anchors;

    // Weathered Leartes/Stormveil dark-fantasy mineral palette (crisp sunlit stone relief, zero Lego!).
    let bedrock_dark = color([0.27, 0.28, 0.31], 1.0);
    let stone_damp = color([0.37, 0.38, 0.40], 1.0);
    let stone_mid = color([0.49, 0.49, 0.48], 1.0);
    let stone_warm = color([0.56, 0.54, 0.50], 1.0);
    let stone_quoin = color([0.63, 0.61, 0.56], 1.0);
    let flagstone = color([0.38, 0.38, 0.39], 1.0);
    let slate_roof = color([0.17, 0.20, 0.25], 1.0);
    let slate_eave = color([0.22, 0.25, 0.30], 1.0);
    let copper_verdigris = color([0.34, 0.46, 0.42], 1.0);
    let timber_oak = color([0.35, 0.24, 0.15], 1.0);
    let timber_dark = color([0.22, 0.15, 0.10], 1.0);
    let cedar_sauna = color([0.56, 0.37, 0.22], 1.0);
    let iron_black = color([0.12, 0.13, 0.15], 1.0);
    let tapestry_oxblood = color([0.34, 0.11, 0.11], 1.0);
    let bronze_aged = color([0.56, 0.44, 0.24], 1.0);
    let linen_cream = color([0.84, 0.80, 0.72], 1.0);
    let stained_amber = color([0.88, 0.68, 0.34], 1.0);
    let stained_cobalt = color([0.28, 0.46, 0.70], 1.0);
    let fire_glow = color([1.0, 0.68, 0.26], 1.0);
    let lantern_warm = color([1.0, 0.80, 0.44], 1.0);
    let spa_water = color([0.18, 0.58, 0.64], 1.0);
    let asphalt_court = color([0.28, 0.29, 0.31], 1.0);

    let p = |x: f32, y: f32, z: f32| anchor + Vec3::new(x, y, z);

    let add_lantern_brazier =
        |b: &mut Batch, blb: &mut Batch, lgt: &mut Vec<Vec3>, pos: Vec3, cast_light: bool| {
            add_surface_frustum(
                b,
                pos,
                0.34,
                0.24,
                0.96,
                8,
                0.0,
                stone_warm,
                Surface::TowerDressedStone,
                true,
            );
            add_surface_frustum(
                b,
                pos + Vec3::Y * 0.96,
                0.26,
                0.38,
                0.34,
                8,
                0.0,
                iron_black,
                Surface::Sheet,
                false,
            );
            blb.box_at(pos + Vec3::Y * 1.32, Vec3::new(0.32, 0.30, 0.32), fire_glow);
            if cast_light {
                lgt.push(pos + Vec3::Y * 1.85);
            }
        };

    // Weathered medieval stone crenellations with chamfered limestone copings (NO white Lego snow bricks!).
    let add_crenellations =
        |b: &mut Batch, a: Vec3, c: Vec3, thickness: f32, merlon_h: f32, spacing: f32| {
            let delta = c - a;
            let len = delta.length();
            if len < 0.5 {
                return;
            }
            let dir = delta / len;
            let yaw = dir.x.atan2(dir.z);
            let rot = Quat::from_rotation_y(yaw);
            let count = ((len / spacing).floor() as usize).max(2);
            // Continuous stone coping stringcourse beneath the parapet embrasures.
            b.surface_oriented_box(
                a.lerp(c, 0.5) - Vec3::Y * 0.14,
                Vec3::new(thickness + 0.18, 0.26, len + 0.4),
                rot,
                stone_quoin,
                Surface::ResidentialLimestone,
            );
            for i in 0..=count {
                let t = i as f32 / count as f32;
                let pos = a.lerp(c, t) + Vec3::Y * (merlon_h * 0.5);
                let tone = if i % 2 == 0 { stone_mid } else { stone_warm };
                b.surface_oriented_box(
                    pos,
                    Vec3::new(thickness, merlon_h, spacing * 0.52),
                    rot,
                    tone,
                    Surface::TowerDressedStone,
                );
                // Thin weathered limestone saddle-coping cap (chamfered stone, NOT white snow!).
                b.surface_oriented_box(
                    pos + Vec3::Y * (merlon_h * 0.5 + 0.06),
                    Vec3::new(thickness + 0.10, 0.12, spacing * 0.56),
                    rot,
                    stone_quoin,
                    Surface::ResidentialLimestone,
                );
            }
        };

    // Smooth 12-sided tapered cylindrical Gothic tower + bell-cast conical slate spire (ZERO Lego boxes!).
    let add_gothic_tower = |b: &mut Batch,
                            center_xz: Vec2,
                            base_y: f32,
                            height: f32,
                            radius: f32,
                            spire_h: f32,
                            bedrock_skirt: bool| {
        // 1. Deep flared battered cylindrical granite bedrock skirt (-46 m into alpine crag),
        //    omitted for roof-mounted central Keep spires so upper suites stay completely hollow!
        if bedrock_skirt {
            let skirt_h = 46.0;
            add_surface_frustum(
                b,
                p(center_xz.x, base_y - skirt_h, center_xz.y),
                radius * 1.52,
                radius * 1.14,
                skirt_h,
                12,
                0.0,
                stone_damp,
                Surface::TowerDressedStone,
                false,
            );
        }
            // 2. Battered lower stone drum plinth (0..2.8 m).
            add_surface_frustum(
                b,
                p(center_xz.x, base_y, center_xz.y),
                radius * 1.14,
                radius * 1.03,
                2.8,
                12,
                0.0,
                stone_damp,
                Surface::TowerDressedStone,
                false,
            );
            // 3. Tapered 12-sided cylindrical main tower shaft.
            add_surface_frustum(
                b,
                p(center_xz.x, base_y + 2.8, center_xz.y),
                radius * 1.03,
                radius * 0.94,
                (height - 3.6).max(2.0),
                12,
                0.0,
                stone_mid,
                Surface::TowerDressedStone,
                false,
            );
            // Molded mid-height & upper limestone stringcourse bands breaking vertical monotony.
            for frac in [0.38_f32, 0.72] {
                let ry = base_y + height * frac;
                let r_band = radius * (1.06 - 0.08 * frac);
                add_surface_frustum(
                    b,
                    p(center_xz.x, ry, center_xz.y),
                    r_band,
                    r_band,
                    0.34,
                    12,
                    0.0,
                    stone_quoin,
                    Surface::ResidentialLimestone,
                    false,
                );
            }
            // Recessed dark arrow-slit lancets on cardinal tower faces.
            for k in 0..4 {
                let ang = k as f32 * FRAC_PI_2;
                let (s, c) = ang.sin_cos();
                let sl_y = base_y + height * 0.56;
                let r_sl = radius * 0.99;
                b.surface_oriented_box(
                    p(center_xz.x + r_sl * c, sl_y, center_xz.y + r_sl * s),
                    Vec3::new(0.16, 1.9, 0.34),
                    Quat::from_rotation_y(-ang),
                    iron_black,
                    Surface::Sheet,
                );
            }
            // 4. Corbelled machicolation crown collar + individual stone corbel brackets!
            let top_y = base_y + height - 0.8;
            add_surface_frustum(
                b,
                p(center_xz.x, top_y, center_xz.y),
                radius * 0.96,
                radius * 1.12,
                0.85,
                12,
                0.0,
                stone_quoin,
                Surface::ResidentialLimestone,
                false,
            );
            add_surface_frustum(
                b,
                p(center_xz.x, top_y + 0.85, center_xz.y),
                radius * 1.12,
                radius * 1.12,
                1.05,
                12,
                0.0,
                stone_mid,
                Surface::TowerDressedStone,
                true,
            );
            for k in 0..12 {
                let ang = k as f32 * (TAU / 12.0);
                let (s, c) = ang.sin_cos();
                b.surface_oriented_box(
                    p(
                        center_xz.x + radius * 1.04 * c,
                        top_y + 0.35,
                        center_xz.y + radius * 1.04 * s,
                    ),
                    Vec3::new(0.32, 0.72, 0.24),
                    Quat::from_rotation_y(-ang),
                    stone_quoin,
                    Surface::ResidentialLimestone,
                );
            }
            // 5. Smooth 12-segment bell-cast conical slate spire (flared eave skirt + steep upper cone)!
            let eave_y = top_y + 1.85;
            let eave_h = spire_h * 0.22;
            let cone_h = spire_h * 0.78;
            add_surface_frustum(
                b,
                p(center_xz.x, eave_y, center_xz.y),
                radius * 1.24,
                radius * 0.84,
                eave_h,
                12,
                0.0,
                slate_eave,
                Surface::Slate,
                false,
            );
            add_surface_frustum(
                b,
                p(center_xz.x, eave_y + eave_h, center_xz.y),
                radius * 0.84,
                0.06,
                cone_h,
                12,
                0.0,
                slate_roof,
                Surface::Slate,
                false,
            );
            // Twin gabled slate dormer lucarnes standing cleanly proud of the conical spire (zero Z-fighting!).
            if radius >= 2.6 {
                for &side in &[-1.0_f32, 1.0] {
                    let dz = side * radius * 0.94;
                    b.surface_box(
                        p(center_xz.x, eave_y + eave_h + 0.56, center_xz.y + dz),
                        Vec3::new(0.88, 1.24, 0.92),
                        stone_warm,
                        Surface::TowerDressedStone,
                    );
                    b.surface_box(
                        p(
                            center_xz.x,
                            eave_y + eave_h + 0.56,
                            center_xz.y + dz + side * 0.48,
                        ),
                        Vec3::new(0.46, 0.82, 0.10),
                        stained_amber,
                        Surface::FacadeGlass,
                    );
                    b.surface_oriented_box(
                        p(
                            center_xz.x,
                            eave_y + eave_h + 1.44,
                            center_xz.y + dz + side * 0.08,
                        ),
                        Vec3::new(1.08, 0.22, 1.18),
                        Quat::from_rotation_x(side * 0.42),
                        slate_roof,
                        Surface::Slate,
                    );
                }
            }
            // Aged verdigris-copper finial spire & orb.
            add_surface_frustum(
                b,
                p(center_xz.x, eave_y + spire_h - 0.1, center_xz.y),
                0.14,
                0.04,
                2.1,
                6,
                0.0,
                copper_verdigris,
                Surface::Sheet,
                false,
            );
        };

    let cy = plan.base_elevation_m;
    let courtyard_dy = 2.0_f32;
    let hall_dy = plan.great_hall_floor_y - cy;
    let spa_dy = plan.spa_floor_y - cy;
    let suite_dy = plan.suite_floor_y - cy;

    // -------------------------------------------------------------------------
    // 1. SLOPED BATTERED GRANITE ESCARPMENT & ORGANIC CRAGGY BEDROCK SPURS (-52 m)
    //    (ZERO wedding-cake tiers and ZERO flat white snow-frosting slabs!)
    // -------------------------------------------------------------------------
    // Upper dressed-stone battered talus escarpment directly under the fortress walls.
    add_battered_prism(
        batch,
        p(0.0, courtyard_dy - 11.0, -6.5),
        42.0,
        66.0,
        33.6,
        56.6,
        11.0,
        stone_damp,
        Surface::TowerDressedStone,
    );
    // Molded weathered limestone cordon/water-table band marking the transition to vertical curtain.
    batch.surface_box(
        p(0.0, courtyard_dy - 0.26, -6.5),
        Vec3::new(34.4, 0.48, 57.4),
        stone_quoin,
        Surface::ResidentialLimestone,
    );
    // Lower broad battered mountain granite root plunging smoothly -42 m into the Cordillera crest.
    add_battered_prism(
        batch,
        p(0.0, courtyard_dy - 52.0, -7.5),
        68.0,
        92.0,
        42.4,
        66.4,
        41.2,
        bedrock_dark,
        Surface::TowerDressedStone,
    );
    // 12 battered raking stone retaining buttresses along the flanks (sloped, not boxy bricks!).
    for side in [-1.0_f32, 1.0] {
        for bz in [-28.0_f32, -18.0, -8.0, 2.0, 12.0] {
            add_battered_prism(
                batch,
                p(side * 18.0, courtyard_dy - 18.0, bz),
                4.2,
                3.6,
                1.8,
                2.0,
                18.2,
                stone_warm,
                Surface::TowerDressedStone,
            );
        }
    }
    // Irregular faceted hexagonal granite cliff spurs growing organically around the summit crag.
    for &(cx, cz, rad, h_drop, phase) in &[
        (-21.5_f32, -33.0_f32, 8.8_f32, 34.0_f32, 0.3_f32),
        (22.0, -32.0, 9.2, 36.0, 1.1),
        (-23.0, -14.0, 7.6, 30.0, 0.8),
        (23.5, -12.0, 8.0, 32.0, 2.0),
        (-21.0, 15.0, 7.2, 28.0, 1.5),
        (21.5, 16.0, 7.5, 29.0, 0.4),
        (0.0, -40.5, 11.5, 38.0, 0.6),
    ] {
        add_surface_frustum(
            batch,
            p(cx, courtyard_dy - h_drop - 6.0, cz),
            rad * 1.48,
            rad * 0.56,
            h_drop,
            6,
            phase,
            bedrock_dark,
            Surface::TowerDressedStone,
            true,
        );
    }

    // -------------------------------------------------------------------------
    // 2. ARCHED GORGE VIADUCT BRIDGE & CASTLE HOTEL PORTE-COCHERE MOTOR COURT (z = +20..+56)
    // -------------------------------------------------------------------------
    // Main arched bridge stone deck (wider 9.2 m carriageway for two-way holiday touring cars!).
    batch.surface_box(
        p(0.0, courtyard_dy - 0.55, 34.0),
        Vec3::new(9.2, 1.1, 28.0),
        flagstone,
        Surface::TowerDressedStone,
    );
    // Asphalt/granite-sett carriageway strip along the viaduct center.
    batch.surface_box(
        p(0.0, courtyard_dy + 0.02, 35.0),
        Vec3::new(6.6, 0.06, 30.0),
        asphalt_court,
        Surface::ParkSetts,
    );
    // 4 battered stone viaduct piers + TRUE CURVED GOTHIC ARCH VAULTS spanning every bay!
    for pz in [23.0_f32, 31.0, 39.0, 47.0] {
        add_battered_prism(
            batch,
            p(0.0, courtyard_dy - 46.0, pz),
            10.2,
            4.2,
            8.4,
            2.4,
            45.2,
            stone_damp,
            Surface::TowerDressedStone,
        );
    }
    for span_z in [27.0_f32, 35.0, 43.0] {
        // Pointed masonry arch ring beneath each viaduct span (east & west arch faces + soffit).
        add_pointed_arch_ring(
            batch,
            p(0.0, courtyard_dy - 4.4, span_z),
            6.8,
            3.6,
            8.6,
            0.78,
            false,
            stone_quoin,
            Surface::ResidentialLimestone,
        );
    }
    // Weathered stone viaduct parapet walls with carved stone coping & coach lanterns.
    for side in [-1.0_f32, 1.0] {
        batch.surface_box(
            p(side * 4.35, courtyard_dy + 0.62, 34.0),
            Vec3::new(0.55, 1.15, 27.5),
            stone_mid,
            Surface::TowerDressedStone,
        );
        batch.surface_box(
            p(side * 4.35, courtyard_dy + 1.24, 34.0),
            Vec3::new(0.68, 0.14, 27.8),
            stone_quoin,
            Surface::ResidentialLimestone,
        );
    }

    // Castle Hotel Arrival Motor Court & Valet Parking Apron (`z = +44..+58`, `x = -12..+12`)!
    add_battered_prism(
        batch,
        p(0.0, courtyard_dy - 36.0, 50.5),
        32.0,
        22.0,
        24.5,
        15.0,
        36.0,
        stone_damp,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        p(0.0, courtyard_dy + 0.03, 50.5),
        Vec3::new(23.6, 0.08, 14.2),
        asphalt_court,
        Surface::ParkSetts,
    );
    // Carved stone wheel-stops & valet bay markers on East & West flanks of the Motor Court.
    for side in [-1.0_f32, 1.0] {
        for bz in [47.5_f32, 52.5] {
            batch.surface_box(
                p(side * 8.2, courtyard_dy + 0.14, bz),
                Vec3::new(3.8, 0.18, 0.24),
                stone_quoin,
                Surface::ResidentialLimestone,
            );
        }
        // Low stone motor-court perimeter balustrade + corner piers.
        batch.surface_box(
            p(side * 11.7, courtyard_dy + 0.55, 50.5),
            Vec3::new(0.52, 1.05, 14.2),
            stone_mid,
            Surface::TowerDressedStone,
        );
    }
    // Timber & Slate Porte-Cochère Arrival Canopy sheltering guest car drop-off (`VALET_ARRIVAL`)!
    let pc_z = 45.5_f32;
    for &(px, pz) in &[
        (-4.8_f32, pc_z - 2.2),
        (4.8, pc_z - 2.2),
        (-4.8, pc_z + 2.2),
        (4.8, pc_z + 2.2),
    ] {
        batch.surface_box(
            p(px, courtyard_dy + 0.45, pz),
            Vec3::new(0.75, 0.90, 0.75),
            stone_quoin,
            Surface::ResidentialLimestone,
        );
        batch.surface_box(
            p(px, courtyard_dy + 2.45, pz),
            Vec3::new(0.32, 3.30, 0.32),
            timber_dark,
            Surface::Oak,
        );
    }
    for side in [-1.0_f32, 1.0] {
        batch.surface_oriented_box(
            p(0.0, courtyard_dy + 4.55, pc_z + side * 1.45),
            Vec3::new(11.4, 0.24, 3.4),
            Quat::from_rotation_x(side * 0.34),
            slate_roof,
            Surface::Slate,
        );
    }
    bulbs.box_at(
        p(0.0, courtyard_dy + 3.95, pc_z),
        Vec3::new(0.38, 0.24, 0.38),
        lantern_warm,
    );
    lights.push(p(0.0, courtyard_dy + 3.55, pc_z));
    // Exterior Carved Limestone Porte-Cochere Arrival Crest facing arriving holiday motorists (+Z)!
    batch.add_sign(
        DiegeticSign::new(
            p(0.0, courtyard_dy + 4.35, pc_z + 2.86),
            Quat::IDENTITY,
            5.6,
            0.95,
            SignStyle::CarvedStone,
            [
                "SCHLOSS CORDILLERA - EST. 1384",
                "ALPINE CASTLE HERITAGE HOTEL | VALET & PORTE-COCHERE",
            ],
        )
        .double_sided(),
    );

    // Descending Stone Alpine Approach Causeway connecting the Motor Court cleanly into the
    // snow-mantled Cordillera ridge (`z = +57..+97`, vertex-to-vertex seamless prisms, ZERO Z-fighting!).
    let ramp_segs = 8usize;
    let ramp_pt = |idx: usize| -> (Vec3, Vec3, f32) {
        let t = idx as f32 / ramp_segs as f32;
        let z = 57.0 + t * 40.0;
        let x = -t * t * 14.0;
        let y = courtyard_dy - t * 11.5;
        // Analytical tangent `(dx/dt, 0, dz/dt)` -> horizontal right normal in XZ plane.
        let tx = -28.0 * t;
        let tz = 40.0;
        let len_xz = tx.hypot(tz).max(1e-4);
        let right = Vec3::new(tz / len_xz, 0.0, -tx / len_xz);
        (p(x, y, z), right, t)
    };
    for r in 0..ramp_segs {
        let (p0, r0, t0) = ramp_pt(r);
        let (p1, r1, t1) = ramp_pt(r + 1);
        let emb_hw0 = 4.6 + t0 * 1.1;
        let emb_hw1 = 4.6 + t1 * 1.1;
        // Continuous deep battered stone retaining embankment (`-28 m` -> road underside `-0.52 m`).
        batch.surface_prism(
            [
                p0 - r0 * (emb_hw0 + 1.4) - Vec3::Y * 28.0,
                p1 - r1 * (emb_hw1 + 1.4) - Vec3::Y * 28.0,
                p1 + r1 * (emb_hw1 + 1.4) - Vec3::Y * 28.0,
                p0 + r0 * (emb_hw0 + 1.4) - Vec3::Y * 28.0,
            ],
            [
                p0 - r0 * emb_hw0 - Vec3::Y * 0.52,
                p1 - r1 * emb_hw1 - Vec3::Y * 0.52,
                p1 + r1 * emb_hw1 - Vec3::Y * 0.52,
                p0 + r0 * emb_hw0 - Vec3::Y * 0.52,
            ],
            stone_damp,
            Surface::TowerDressedStone,
        );
        // Seamless paved granite-sett mountain road deck (`-0.52 m .. +0.02 m`, zero segment overlap!).
        let deck_hw = 4.10_f32;
        batch.surface_prism(
            [
                p0 - r0 * deck_hw - Vec3::Y * 0.52,
                p1 - r1 * deck_hw - Vec3::Y * 0.52,
                p1 + r1 * deck_hw - Vec3::Y * 0.52,
                p0 + r0 * deck_hw - Vec3::Y * 0.52,
            ],
            [
                p0 - r0 * deck_hw + Vec3::Y * 0.02,
                p1 - r1 * deck_hw + Vec3::Y * 0.02,
                p1 + r1 * deck_hw + Vec3::Y * 0.02,
                p0 + r0 * deck_hw + Vec3::Y * 0.02,
            ],
            asphalt_court,
            Surface::ParkSetts,
        );
        // Continuous flanking stone guard parapets (`+0.02 m .. +0.88 m`).
        for side in [-1.0_f32, 1.0] {
            let inner = 3.62_f32 * side;
            let outer = 4.12_f32 * side;
            let (a_off, b_off) = if side < 0.0 {
                (outer, inner)
            } else {
                (inner, outer)
            };
            batch.surface_prism(
                [
                    p0 + r0 * a_off + Vec3::Y * 0.02,
                    p1 + r1 * a_off + Vec3::Y * 0.02,
                    p1 + r1 * b_off + Vec3::Y * 0.02,
                    p0 + r0 * b_off + Vec3::Y * 0.02,
                ],
                [
                    p0 + r0 * a_off + Vec3::Y * 0.88,
                    p1 + r1 * a_off + Vec3::Y * 0.88,
                    p1 + r1 * b_off + Vec3::Y * 0.88,
                    p0 + r0 * b_off + Vec3::Y * 0.88,
                ],
                stone_quoin,
                Surface::ResidentialLimestone,
            );
        }
    }

    // Real catalog holiday touring cars parked cleanly at the Porte-Cochère & Valet Bay #1/#2!
    add_fixture(
        batch,
        "kits/models/street-sedan.glb",
        p(-1.4, courtyard_dy + 0.06, 45.5),
        0.0,
        1.0,
    );
    add_fixture(
        batch,
        "kits/models/street-sedan.glb",
        p(9.0, courtyard_dy + 0.06, 49.5),
        -FRAC_PI_2,
        1.0,
    );
    add_fixture(
        batch,
        "kits/models/street-sedan.glb",
        p(-8.4, courtyard_dy + 0.06, 50.0),
        FRAC_PI_2,
        1.0,
    );
    // Bellhop luggage trolley + holiday suitcases waiting beneath the Porte-Cochère!
    add_fixture(
        batch,
        "kits/models/airport178-cart-bay.glb",
        p(3.5, courtyard_dy + 0.06, 44.2),
        -0.4,
        0.95,
    );
    add_fixture(
        batch,
        "kits/models/airport178-carry-on.glb",
        p(2.7, courtyard_dy + 0.06, 44.8),
        0.3,
        1.0,
    );

    add_lantern_brazier(batch, bulbs, lights, p(-4.1, courtyard_dy, 42.0), true);
    add_lantern_brazier(batch, bulbs, lights, p(4.1, courtyard_dy, 42.0), false);
    add_lantern_brazier(batch, bulbs, lights, p(-4.1, courtyard_dy, 23.0), true);
    add_lantern_brazier(batch, bulbs, lights, p(4.1, courtyard_dy, 23.0), false);

    // -------------------------------------------------------------------------
    // 3. TWIN-TOWER BARBICAN GATEHOUSE & POINTED GOTHIC PORTAL (z = +11..+20)
    // -------------------------------------------------------------------------
    add_gothic_tower(batch, Vec2::new(-8.4, 16.0), courtyard_dy, 16.5, 3.7, 8.6, true);
    add_gothic_tower(batch, Vec2::new(8.4, 16.0), courtyard_dy, 16.5, 3.7, 8.6, true);

    // Gatehouse flanking piers & upper Portcullis Winch Chamber.
    batch.surface_box(
        p(-4.6, courtyard_dy + 3.2, 15.8),
        Vec3::new(2.4, 6.4, 7.6),
        stone_damp,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        p(4.6, courtyard_dy + 3.2, 15.8),
        Vec3::new(2.4, 6.4, 7.6),
        stone_damp,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        p(0.0, courtyard_dy + 9.4, 15.8),
        Vec3::new(11.6, 5.2, 7.8),
        stone_mid,
        Surface::TowerDressedStone,
    );
    // Pointed Gothic stone arch voussoirs framing the Barbican carriageway entrance!
    add_pointed_arch_ring(
        batch,
        p(0.0, courtyard_dy + 4.2, 19.55),
        6.6,
        2.9,
        0.95,
        0.58,
        true,
        stone_quoin,
        Surface::ResidentialLimestone,
    );
    add_crenellations(
        batch,
        p(-5.2, courtyard_dy + 12.0, 19.35),
        p(5.2, courtyard_dy + 12.0, 19.35),
        0.72,
        1.05,
        1.9,
    );
    // Barbican Gatehouse carved crest overlooking the viaduct bridge (+Z).
    batch.add_sign(
        DiegeticSign::new(
            p(0.0, courtyard_dy + 9.85, 19.80),
            Quat::IDENTITY,
            4.8,
            0.92,
            SignStyle::CarvedStone,
            ["CORDILLERA BARBICAN GATE", "ROYAL KEEP & THERMAL GROTTO"],
        ),
    );
    // Raised wrought-iron Portcullis lattice tucked cleanly inside upper arch (non-coplanar depths).
    for ix in -2..=2 {
        batch.surface_box(
            p(ix as f32 * 1.1, courtyard_dy + 5.1, 18.85),
            Vec3::new(0.11, 2.8, 0.13),
            iron_black,
            Surface::Sheet,
        );
    }
    for iy in [4.1_f32, 5.1, 6.1] {
        batch.surface_box(
            p(0.0, courtyard_dy + iy, 18.85),
            Vec3::new(4.9, 0.11, 0.09),
            iron_black,
            Surface::Sheet,
        );
    }
    // Weathered antique oxblood & aged bronze heraldic cloth banners (muted, realistic fabric).
    for bx in [-5.6_f32, 5.6] {
        batch.surface_box(
            p(bx, courtyard_dy + 8.6, 19.82),
            Vec3::new(1.15, 3.8, 0.08),
            tapestry_oxblood,
            Surface::Carpet,
        );
        batch.surface_box(
            p(bx, courtyard_dy + 8.6, 19.88),
            Vec3::new(0.24, 3.1, 0.05),
            bronze_aged,
            Surface::Sheet,
        );
    }

    // -------------------------------------------------------------------------
    // 4. OUTER BAILEY COURTYARD, SLOPED CURTAIN RAMPARTS & 4 CORNER DRUM TOWERS
    // -------------------------------------------------------------------------
    batch.surface_box(
        p(0.0, courtyard_dy - 0.25, -1.0),
        Vec3::new(30.4, 0.50, 26.4),
        flagstone,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        p(0.0, courtyard_dy + 0.03, 3.5),
        Vec3::new(6.2, 0.06, 19.0),
        stone_warm,
        Surface::ResidentialLimestone,
    );
    // Sloped battered West & East curtain walls with timber rampart gallery & stone buttresses.
    for side in [-1.0_f32, 1.0] {
        let wx = side * 15.2;
        add_battered_prism(
            batch,
            p(wx, courtyard_dy, 0.5),
            3.3,
            28.4,
            2.4,
            28.0,
            8.8,
            stone_mid,
            Surface::TowerDressedStone,
        );
        batch.surface_box(
            p(wx - side * 1.75, courtyard_dy + 6.9, 0.5),
            Vec3::new(1.85, 0.34, 24.8),
            timber_oak,
            Surface::Oak,
        );
        add_crenellations(
            batch,
            p(wx + side * 0.85, courtyard_dy + 8.8, -11.8),
            p(wx + side * 0.85, courtyard_dy + 8.8, 11.8),
            0.72,
            1.05,
            2.3,
        );
        for bz in [-9.0_f32, -3.0, 3.0, 9.0] {
            add_battered_prism(
                batch,
                p(wx + side * 1.65, courtyard_dy, bz),
                1.5,
                1.55,
                0.85,
                1.15,
                7.6,
                stone_warm,
                Surface::ResidentialLimestone,
            );
        }
    }
    // 4 Smooth Cylindrical Corner Watchtowers.
    add_gothic_tower(batch, Vec2::new(-16.0, 12.5), courtyard_dy, 14.2, 3.0, 6.8, true);
    add_gothic_tower(batch, Vec2::new(16.0, 12.5), courtyard_dy, 14.2, 3.0, 6.8, true);
    add_gothic_tower(batch, Vec2::new(-16.0, -12.5), courtyard_dy, 16.0, 3.2, 7.4, true);
    add_gothic_tower(batch, Vec2::new(16.0, -12.5), courtyard_dy, 16.0, 3.2, 7.4, true);

    // Carved 8-sided stone Courtyard Wellhouse with pitched slate roof + winter seating terrace!
    add_surface_frustum(
        batch,
        p(-6.5, courtyard_dy, 2.8),
        1.15,
        1.10,
        1.05,
        8,
        0.0,
        stone_warm,
        Surface::ResidentialLimestone,
        false,
    );
    add_surface_frustum(
        batch,
        p(-6.5, courtyard_dy + 2.55, 2.8),
        1.65,
        0.06,
        1.35,
        8,
        0.0,
        slate_roof,
        Surface::Slate,
        false,
    );
    for sx in [-0.88_f32, 0.88] {
        batch.surface_box(
            p(-6.5 + sx, courtyard_dy + 1.80, 2.8),
            Vec3::new(0.18, 1.65, 0.18),
            timber_dark,
            Surface::Oak,
        );
    }
    // Heritage Souvenir & Postcard Kiosk tucked along the East Bailey wall (Stage 13!).
    batch.surface_box(
        p(10.8, courtyard_dy + 1.65, 3.0),
        Vec3::new(3.2, 3.3, 4.6),
        timber_dark,
        Surface::Oak,
    );
    batch.surface_oriented_box(
        p(10.6, courtyard_dy + 3.65, 3.0),
        Vec3::new(4.0, 0.24, 5.2),
        Quat::from_rotation_z(0.28),
        slate_roof,
        Surface::Slate,
    );
    add_fixture(
        batch,
        "kits/models/home-activity-trestle-table.glb",
        p(8.6, courtyard_dy + 0.04, 3.0),
        FRAC_PI_2,
        0.95,
    );
    // Exterior Heritage Bookshop & Souvenir Kiosk chalkboard facing courtyard (-X)!
    batch.add_sign(
        DiegeticSign::new(
            p(9.12, courtyard_dy + 2.55, 3.0),
            Quat::from_rotation_y(-FRAC_PI_2),
            2.6,
            0.78,
            SignStyle::Chalkboard,
            [
                "HERITAGE BOOKSHOP & POSTCARDS",
                "ALPINE MAPS | HOT CIDER $6 | HONEYCRISP $3",
            ],
        ),
    );
    add_fixture(
        batch,
        "kits/models/airport175-bench.glb",
        p(8.2, courtyard_dy + 0.04, -1.5),
        FRAC_PI_2,
        1.0,
    );
    // Outer Bailey alpine bistro terrace tables, potted conifers & iron courtyard sconces!
    for &(tx, tz) in &[(6.8_f32, 6.4_f32), (-7.4, -2.2)] {
        add_fixture(
            batch,
            "kits/models/home-activity-round-table.glb",
            p(tx, courtyard_dy + 0.04, tz),
            0.0,
            0.95,
        );
        add_fixture(
            batch,
            "kits/models/home-activity-dining-chair.glb",
            p(tx - 0.85, courtyard_dy + 0.04, tz),
            FRAC_PI_2,
            0.95,
        );
        add_fixture(
            batch,
            "kits/models/home-activity-dining-chair.glb",
            p(tx + 0.85, courtyard_dy + 0.04, tz),
            -FRAC_PI_2,
            0.95,
        );
    }
    for &(px, pz) in &[
        (-5.6_f32, -4.4_f32),
        (5.6, -4.4),
        (-9.6, 5.2),
        (9.6, 6.6),
    ] {
        add_fixture(
            batch,
            "kits/models/houseplant-evergreen.glb",
            p(px, courtyard_dy + 0.04, pz),
            0.4,
            1.25,
        );
    }

    // Broad ceremonial Grand Stair leading from Outer Bailey up to Great Hall portal.
    let stair_steps = 8usize;
    for s in 0..stair_steps {
        let f = (s + 1) as f32 / stair_steps as f32;
        let sh = (hall_dy - courtyard_dy) * f;
        batch.surface_box(
            p(0.0, courtyard_dy + sh * 0.5, -5.5 - s as f32 * 0.68),
            Vec3::new(8.2, sh, 0.72),
            stone_warm,
            Surface::ResidentialLimestone,
        );
    }
    add_lantern_brazier(batch, bulbs, lights, p(-4.8, courtyard_dy, -4.8), true);
    add_lantern_brazier(batch, bulbs, lights, p(4.8, courtyard_dy, -4.8), true);
    // `v43` Warm Outer Bailey Courtyard Brazier Lanterns (lifts late-afternoon courtyard out of dark shadow!)
    add_lantern_brazier(batch, bulbs, lights, p(-7.2, courtyard_dy, 2.0), true);
    add_lantern_brazier(batch, bulbs, lights, p(7.2, courtyard_dy, 2.0), true);
    add_lantern_brazier(batch, bulbs, lights, p(-4.2, courtyard_dy, 8.5), true);
    add_lantern_brazier(batch, bulbs, lights, p(4.2, courtyard_dy, 8.5), true);
    lights.push(p(-5.5, courtyard_dy + 4.8, 1.5));
    lights.push(p(5.5, courtyard_dy + 4.8, 1.5));

    // -------------------------------------------------------------------------
    // 5. DOUBLE-HEIGHT RIBBED-VAULT GREAT HALL — CONCIERGE & HERITAGE BANQUET (z = -25..-11)
    // -------------------------------------------------------------------------
    let hall_w = 24.0_f32;
    let hall_d = 14.0_f32;
    let hall_h = 11.4_f32;
    let hall_z = -18.0_f32;
    let plinth_h = (hall_dy - courtyard_dy).max(1.0) + 1.2;
    add_battered_prism(
        batch,
        p(0.0, hall_dy - plinth_h, hall_z),
        hall_w + 2.6,
        hall_d + 2.8,
        hall_w + 1.4,
        hall_d + 1.6,
        plinth_h,
        stone_damp,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        p(0.0, hall_dy - 0.18, hall_z),
        Vec3::new(hall_w + 2.0, 0.36, hall_d + 2.2),
        stone_quoin,
        Surface::ResidentialLimestone,
    );
    // Warm aged oak & flagstone Great Hall floor + antique woven tapestry runner.
    batch.surface_box(
        p(0.0, hall_dy - 0.25, hall_z),
        Vec3::new(hall_w, 0.50, hall_d),
        flagstone,
        Surface::Terrazzo,
    );
    batch.surface_box(
        p(0.0, hall_dy + 0.03, hall_z),
        Vec3::new(hall_w - 5.2, 0.05, 3.2),
        tapestry_oxblood,
        Surface::Carpet,
    );
    add_fixture(
        batch,
        "kits/models/home-activity-rug-madder-kilim.glb",
        p(-7.2, hall_dy + 0.04, hall_z),
        0.0,
        1.35,
    );

    let bay_xs = [-9.0_f32, -4.5, 0.0, 4.5, 9.0];
    for side in [-1.0_f32, 1.0] {
        let wz = hall_z + side * (hall_d * 0.5);
        if side > 0.0 {
            for wing in [-1.0_f32, 1.0] {
                batch.surface_box(
                    p(wing * 6.9, hall_dy + 1.1, wz),
                    Vec3::new(10.2, 2.2, 0.95),
                    stone_mid,
                    Surface::TowerDressedStone,
                );
            }
            // Grand recessed fumed-oak & wrought-iron arched portal doors.
            batch.surface_box(
                p(0.0, hall_dy + 2.7, wz - 0.16),
                Vec3::new(3.1, 5.4, 0.22),
                timber_dark,
                Surface::DoorTimber,
            );
            add_pointed_arch_ring(
                batch,
                p(0.0, hall_dy + 4.4, wz + 0.36),
                3.6,
                2.2,
                0.78,
                0.42,
                true,
                stone_quoin,
                Surface::ResidentialLimestone,
            );
            for band_y in [1.1_f32, 2.7, 4.3] {
                batch.surface_box(
                    p(0.0, hall_dy + band_y, wz + 0.02),
                    Vec3::new(2.9, 0.12, 0.08),
                    iron_black,
                    Surface::Sheet,
                );
            }
        } else {
            batch.surface_box(
                p(0.0, hall_dy + 1.1, wz),
                Vec3::new(hall_w, 2.2, 0.95),
                stone_mid,
                Surface::TowerDressedStone,
            );
        }
        batch.surface_box(
            p(0.0, hall_dy + 10.1, wz),
            Vec3::new(hall_w, 2.6, 1.05),
            stone_mid,
            Surface::TowerDressedStone,
        );
        // Stone wall piers + sloped Gothic flying buttresses grounded cleanly to courtyard.
        let buttress_bot = courtyard_dy - 0.5;
        let buttress_top = hall_dy + 7.6;
        let buttress_h = (buttress_top - buttress_bot).max(7.8);
        for px in [-11.5_f32, -6.75, -2.25, 2.25, 6.75, 11.5] {
            batch.surface_box(
                p(px, hall_dy + hall_h * 0.5, wz),
                Vec3::new(1.50, hall_h, 1.15),
                stone_warm,
                Surface::TowerDressedStone,
            );
            add_battered_prism(
                batch,
                p(px, buttress_bot, wz + side * 2.5),
                1.48,
                1.85,
                0.96,
                1.25,
                buttress_h,
                stone_damp,
                Surface::TowerDressedStone,
            );
            // Tapered Gothic pinnacle cap crowning each flying buttress pier!
            add_surface_frustum(
                batch,
                p(px, buttress_top, wz + side * 2.5),
                0.56,
                0.05,
                2.1,
                4,
                0.785,
                stone_quoin,
                Surface::ResidentialLimestone,
                false,
            );
            batch.surface_oriented_box(
                p(px, hall_dy + 7.6, wz + side * 1.28),
                Vec3::new(0.56, 3.0, 0.62),
                Quat::from_rotation_x(side * 0.62),
                stone_quoin,
                Surface::ResidentialLimestone,
            );
        }
        // Recessed pointed Gothic lancet stained-glass windows!
        for (bi, &bx) in bay_xs.iter().enumerate() {
            if side > 0.0 && bi == 2 {
                continue;
            }
            let glass_tint = if bi % 2 == 0 {
                stained_amber
            } else {
                stained_cobalt
            };
            batch.surface_box(
                p(bx, hall_dy + 5.5, wz),
                Vec3::new(2.15, 6.2, 0.14),
                glass_tint,
                Surface::FacadeGlass,
            );
            add_pointed_arch_ring(
                batch,
                p(bx, hall_dy + 7.2, wz + side * 0.25),
                2.35,
                1.55,
                0.48,
                0.28,
                true,
                stone_quoin,
                Surface::ResidentialLimestone,
            );
            batch.surface_box(
                p(bx, hall_dy + 5.4, wz),
                Vec3::new(0.18, 6.2, 0.36),
                stone_quoin,
                Surface::ResidentialLimestone,
            );
            batch.surface_box(
                p(bx, hall_dy + 5.5, wz),
                Vec3::new(2.25, 0.18, 0.30),
                stone_quoin,
                Surface::ResidentialLimestone,
            );
        }
    }
    // Smooth pitched stone Great Hall gables (ZERO stair-stepped blocks!) + tall twin stone chimneys.
    for side in [-1.0_f32, 1.0] {
        let gx = side * (hall_w * 0.5);
        batch.surface_box(
            p(gx, hall_dy + hall_h * 0.5, hall_z),
            Vec3::new(1.05, hall_h, hall_d),
            stone_mid,
            Surface::TowerDressedStone,
        );
        add_smooth_gable_along_z(
            batch,
            anchor.x + gx,
            anchor.y + hall_dy + hall_h,
            anchor.z + hall_z,
            hall_d,
            4.6,
            1.02,
            stone_mid,
            Surface::TowerDressedStone,
        );
    }
    // Tall tapered stone Great Hearth chimney stack rising above the East gable ridge.
    add_battered_prism(
        batch,
        p(hall_w * 0.5 + 0.1, hall_dy + hall_h + 1.8, hall_z),
        2.4,
        3.2,
        1.5,
        2.0,
        7.8,
        stone_damp,
        Surface::TowerDressedStone,
    );

    // Ribbed-Vault Gothic nave columns, arches & smooth steep slate roof plates.
    for &rx in &[-9.0_f32, -4.5, 0.0, 4.5, 9.0] {
        for side in [-1.0_f32, 1.0] {
            batch.surface_oriented_box(
                p(rx, hall_dy + hall_h + 1.5, hall_z + side * 3.4),
                Vec3::new(0.58, 8.2, 0.58),
                Quat::from_rotation_x(-side * 0.90),
                stone_quoin,
                Surface::ResidentialLimestone,
            );
            add_surface_frustum(
                batch,
                p(rx, hall_dy, hall_z + side * (hall_d * 0.5 - 0.85)),
                0.42,
                0.38,
                hall_h,
                8,
                0.0,
                stone_quoin,
                Surface::ResidentialLimestone,
                false,
            );
        }
    }
    // Smooth pitched Great Hall slate roof & timber ceiling: clamp North (`side < 0`) slope strictly
    // south of the hollow Keep wall (`keep_z + 5.9 = -23.1`) so zero roof ever pokes into the Tower Suite!
    for side in [-1.0_f32, 1.0] {
        let (roof_z_off, roof_span, ceil_z_off, ceil_span) = if side < 0.0 {
            (-2.55_f32, 5.6_f32, -2.50_f32, 5.4_f32)
        } else {
            (3.75_f32, 8.9_f32, 3.65_f32, 8.2_f32)
        };
        batch.surface_oriented_box(
            p(0.0, hall_dy + hall_h + 2.35, hall_z + roof_z_off),
            Vec3::new(hall_w + 1.6, 0.48, roof_span),
            Quat::from_rotation_x(side * 0.56),
            slate_roof,
            Surface::Slate,
        );
        batch.surface_oriented_box(
            p(0.0, hall_dy + hall_h + 1.98, hall_z + ceil_z_off),
            Vec3::new(hall_w - 0.8, 0.22, ceil_span),
            Quat::from_rotation_x(side * 0.56),
            timber_dark,
            Surface::Oak,
        );
    }
    // Mezzanine Library Overlook (`L+2`) with oak bookshelves & reading chairs (`Stage 7`).
    let mezz_y = hall_dy + 5.2;
    batch.surface_box(
        p(0.0, mezz_y, hall_z - 4.7),
        Vec3::new(hall_w - 2.2, 0.38, 3.6),
        timber_oak,
        Surface::Oak,
    );
    batch.surface_box(
        p(0.0, mezz_y + 0.95, hall_z - 2.95),
        Vec3::new(hall_w - 2.2, 0.14, 0.16),
        timber_dark,
        Surface::Oak,
    );
    for bal_x in (-10..=10).step_by(2) {
        batch.surface_box(
            p(bal_x as f32, mezz_y + 0.50, hall_z - 2.95),
            Vec3::new(0.12, 0.88, 0.12),
            timber_oak,
            Surface::Oak,
        );
    }
    for bx in [-7.5_f32, -2.5, 2.5, 7.5] {
        add_fixture(
            batch,
            "kits/models/home-activity-bookcase.glb",
            p(bx, mezz_y + 0.20, hall_z - 6.0),
            0.0,
            1.0,
        );
    }
    // Mezzanine Library reading nook armchairs & warm study lamps overlooking the Great Hall!
    for &(rx, yaw) in &[(-5.0_f32, 0.35_f32), (0.0, 0.0), (5.0, -0.35)] {
        add_fixture(
            batch,
            "kits/models/living-armchair.glb",
            p(rx, mezz_y + 0.20, hall_z - 4.4),
            yaw,
            0.95,
        );
    }
    add_fixture(
        batch,
        "kits/models/home-activity-round-table.glb",
        p(-2.5, mezz_y + 0.20, hall_z - 4.2),
        0.0,
        0.85,
    );
    add_fixture(
        batch,
        "kits/models/home-activity-desk-lamp.glb",
        p(-2.5, mezz_y + 0.96, hall_z - 4.2),
        0.0,
        0.95,
    );

    // 6 Rich Hanging Woven Wall Tapestries (oxblood/gold, forest/bronze, indigo/gold) on iron rods!
    let tapestry_forest = color([0.14, 0.28, 0.19], 1.0);
    let tapestry_indigo = color([0.14, 0.19, 0.34], 1.0);
    for (ti, &tx) in [-9.0_f32, -4.5, 4.5, 9.0].iter().enumerate() {
        let tap_tone = match ti % 3 {
            0 => tapestry_oxblood,
            1 => tapestry_forest,
            _ => tapestry_indigo,
        };
        let tz_n = hall_z - hall_d * 0.5 + 0.56;
        // Wrought-iron hanging rod + woven textile + antique gold heraldic border stripe.
        batch.surface_box(
            p(tx, hall_dy + 4.55, tz_n),
            Vec3::new(2.10, 0.07, 0.08),
            iron_black,
            Surface::Sheet,
        );
        batch.surface_box(
            p(tx, hall_dy + 2.95, tz_n + 0.02),
            Vec3::new(1.75, 3.10, 0.06),
            tap_tone,
            Surface::Carpet,
        );
        batch.surface_box(
            p(tx, hall_dy + 2.95, tz_n + 0.07),
            Vec3::new(0.32, 2.55, 0.04),
            bronze_aged,
            Surface::Sheet,
        );
    }
    // Two tall West-wall heraldic tapestries flanking the Concierge Reception Desk!
    for (wi, &wz) in [hall_z - 3.6_f32, hall_z + 3.6].iter().enumerate() {
        let tap_tone = if wi == 0 {
            tapestry_oxblood
        } else {
            tapestry_forest
        };
        let wx_in = -hall_w * 0.5 + 0.60;
        batch.surface_box(
            p(wx_in, hall_dy + 5.8, wz),
            Vec3::new(0.08, 0.08, 2.2),
            iron_black,
            Surface::Sheet,
        );
        batch.surface_box(
            p(wx_in + 0.02, hall_dy + 3.8, wz),
            Vec3::new(0.06, 3.9, 1.85),
            tap_tone,
            Surface::Carpet,
        );
        batch.surface_box(
            p(wx_in + 0.07, hall_dy + 3.8, wz),
            Vec3::new(0.04, 3.1, 0.34),
            bronze_aged,
            Surface::Sheet,
        );
    }

    // Two grand East-wall heraldic tapestries flanking the Great Hearth hood (clearly visible from full hall!).
    for (ei, &ez) in [hall_z - 4.5_f32, hall_z + 4.5].iter().enumerate() {
        let tap_tone = if ei == 0 {
            tapestry_oxblood
        } else {
            tapestry_forest
        };
        let ex_in = hall_w * 0.5 - 0.62;
        batch.surface_box(
            p(ex_in, hall_dy + 6.4, ez),
            Vec3::new(0.08, 0.08, 2.35),
            iron_black,
            Surface::Sheet,
        );
        batch.surface_box(
            p(ex_in - 0.03, hall_dy + 4.2, ez),
            Vec3::new(0.06, 4.2, 1.95),
            tap_tone,
            Surface::Carpet,
        );
        batch.surface_box(
            p(ex_in - 0.08, hall_dy + 4.2, ez),
            Vec3::new(0.04, 3.3, 0.36),
            bronze_aged,
            Surface::Sheet,
        );
    }
    // Hooded Tapered Great Hearth on East wall + roaring firelight, mantlepiece & hearth lounge!
    batch.surface_box(
        p(hall_w * 0.5 - 1.05, hall_dy + 1.5, hall_z),
        Vec3::new(1.35, 3.0, 4.6),
        stone_warm,
        Surface::TowerDressedStone,
    );
    // Carved limestone hearth mantle shelf + brass candlesticks + framed alpine oil painting!
    batch.surface_box(
        p(hall_w * 0.5 - 1.25, hall_dy + 2.98, hall_z),
        Vec3::new(1.85, 0.18, 4.9),
        stone_quoin,
        Surface::ResidentialLimestone,
    );
    for cz in [-1.6_f32, -1.2, 1.2, 1.6] {
        batch.surface_box(
            p(hall_w * 0.5 - 1.75, hall_dy + 3.24, hall_z + cz),
            Vec3::new(0.10, 0.34, 0.10),
            bronze_aged,
            Surface::Sheet,
        );
        bulbs.box_at(
            p(hall_w * 0.5 - 1.75, hall_dy + 3.48, hall_z + cz),
            Vec3::new(0.08, 0.14, 0.08),
            fire_glow,
        );
    }
    add_fixture(
        batch,
        "kits/models/domestic76-bedroom-landscape.glb",
        p(hall_w * 0.5 - 1.72, hall_dy + 3.85, hall_z),
        -FRAC_PI_2,
        1.55,
    );
    // Stacked split oak firewood cradle + iron fireplace tools beside Great Hearth!
    for log_i in 0..4 {
        batch.surface_box(
            p(
                hall_w * 0.5 - 1.95,
                hall_dy + 0.16 + (log_i / 2) as f32 * 0.18,
                hall_z + 2.75 + (log_i % 2) as f32 * 0.22,
            ),
            Vec3::new(0.62, 0.15, 0.17),
            timber_oak,
            Surface::Oak,
        );
    }
    add_battered_prism(
        batch,
        p(hall_w * 0.5 - 1.0, hall_dy + 3.06, hall_z),
        1.55,
        4.6,
        0.95,
        2.5,
        4.14,
        stone_quoin,
        Surface::ResidentialLimestone,
    );
    // Strictly proud firebox recess (`front = -2.06` vs hearth stone `-1.725`, ZERO Z-fighting!).
    batch.surface_box(
        p(hall_w * 0.5 - 1.88, hall_dy + 1.12, hall_z),
        Vec3::new(0.36, 2.05, 2.45),
        iron_black,
        Surface::Sheet,
    );
    bulbs.box_at(
        p(hall_w * 0.5 - 2.02, hall_dy + 0.68, hall_z),
        Vec3::new(0.24, 0.84, 1.65),
        fire_glow,
    );
    lights.push(p(hall_w * 0.5 - 2.8, hall_dy + 2.4, hall_z));
    lights.push(p(-2.5, hall_dy + 3.4, hall_z));
    lights.push(p(3.0, hall_dy + 3.4, hall_z));
    // Warm west-gallery concierge & banquet sconce fills (eliminates dim foreground corners!).
    lights.push(p(-7.5, hall_dy + 3.6, hall_z - 3.6));
    lights.push(p(-7.5, hall_dy + 3.6, hall_z + 3.6));

    // Hearthside Fireside Lounge (East Bay): kilim rug, walnut coffee table, cognac & armchairs!
    add_fixture(
        batch,
        "kits/models/home-activity-rug-moss-medallion.glb",
        p(7.5, hall_dy + 0.04, hall_z),
        0.0,
        1.40,
    );
    add_fixture(
        batch,
        "kits/models/focal-walnut-table.glb",
        p(7.9, hall_dy + 0.04, hall_z),
        FRAC_PI_2,
        1.05,
    );
    add_fixture(
        batch,
        "kits/models/service-carafe.glb",
        p(7.9, hall_dy + 0.52, hall_z - 0.18),
        0.3,
        1.0,
    );
    add_fixture(
        batch,
        "kits/models/living-armchair.glb",
        p(6.8, hall_dy + 0.04, hall_z - 2.4),
        -0.8,
        1.05,
    );
    add_fixture(
        batch,
        "kits/models/living-armchair.glb",
        p(6.8, hall_dy + 0.04, hall_z + 2.4),
        -2.3,
        1.05,
    );

    // Castle Hotel Concierge Reception Desk on West Bay (`Stage 5`: check-in, key rack, ledger & bell-cart)!
    batch.surface_box(
        p(-8.8, hall_dy + 0.56, hall_z),
        Vec3::new(1.15, 1.12, 4.2),
        timber_dark,
        Surface::Oak,
    );
    batch.surface_box(
        p(-8.8, hall_dy + 1.14, hall_z),
        Vec3::new(1.32, 0.08, 4.4),
        stone_quoin,
        Surface::ResidentialLimestone,
    );
    // Brass concierge bell, leather guest register ledger, and wall key-cubby pigeonhole cabinet!
    batch.surface_box(
        p(-8.5, hall_dy + 1.21, hall_z + 0.25),
        Vec3::new(0.42, 0.06, 0.58),
        tapestry_oxblood,
        Surface::Carpet,
    );
    add_surface_frustum(
        batch,
        p(-8.4, hall_dy + 1.18, hall_z + 0.85),
        0.10,
        0.04,
        0.09,
        8,
        0.0,
        bronze_aged,
        Surface::Sheet,
        true,
    );
    // Wall key-cubby rack mounted behind Concierge Desk on West wall (`x = -11.3`).
    batch.surface_box(
        p(-11.2, hall_dy + 1.85, hall_z),
        Vec3::new(0.32, 1.85, 2.4),
        timber_dark,
        Surface::Oak,
    );
    // Brushed Brass Concierge & Reception Plaque above key rack facing Great Hall (+X)!
    batch.add_sign(
        DiegeticSign::new(
            p(-11.0, hall_dy + 3.18, hall_z),
            Quat::from_rotation_y(FRAC_PI_2),
            2.5,
            0.72,
            SignStyle::BrushedBrass,
            [
                "CONCIERGE & RECEPTION",
                "CHECK-IN 15:00 | GREAT HALL BANQUET 20:00",
            ],
        ),
    );
    // Great Hall Tonight's Heritage Feast menu easel near Hearthside Lounge facing West (-X)!
    batch.add_sign(
        DiegeticSign::new(
            p(hall_w * 0.5 - 1.90, hall_dy + 2.35, hall_z - 3.35),
            Quat::from_rotation_y(-FRAC_PI_2),
            1.65,
            0.95,
            SignStyle::Chalkboard,
            [
                "TONIGHT'S CASTLE FEAST",
                "VENISON WELLINGTON $48",
                "ALPINE RACLETTE BURGER $23",
                "BAROLO RISERVA | AMARO",
            ],
        ),
    );
    for row in 0..3 {
        for col in -2..=2 {
            batch.surface_box(
                p(
                    -11.0,
                    hall_dy + 1.25 + row as f32 * 0.48,
                    hall_z + col as f32 * 0.42,
                ),
                Vec3::new(0.08, 0.14, 0.08),
                bronze_aged,
                Surface::Sheet,
            );
        }
    }
    add_fixture(
        batch,
        "kits/models/home-activity-desk-lamp.glb",
        p(-8.6, hall_dy + 1.18, hall_z - 1.2),
        0.0,
        1.0,
    );
    add_fixture(
        batch,
        "kits/models/airport178-cart-bay.glb",
        p(-6.4, hall_dy + 0.04, hall_z + 4.4),
        -0.5,
        0.92,
    );
    add_fixture(
        batch,
        "kits/models/airport178-carry-on.glb",
        p(-5.7, hall_dy + 0.04, hall_z + 4.9),
        0.4,
        1.0,
    );
    // Potted alpine evergreens flanking the Grand South Entrance Portal!
    for px in [-2.4_f32, 2.4] {
        add_fixture(
            batch,
            "kits/models/houseplant-evergreen.glb",
            p(px, hall_dy + 0.04, hall_z + hall_d * 0.5 - 1.45),
            0.0,
            1.15,
        );
    }
    // Chamber-Music Corner Dais (SW Bay) with floor lamp, music stand & cellist seating!
    batch.surface_box(
        p(-8.8, hall_dy + 0.14, hall_z + 4.7),
        Vec3::new(3.4, 0.28, 3.0),
        timber_oak,
        Surface::Oak,
    );
    add_fixture(
        batch,
        "kits/models/bedroom136-floor-lamps.glb",
        p(-10.0, hall_dy + 0.28, hall_z + 5.4),
        0.0,
        1.05,
    );
    add_fixture(
        batch,
        "kits/models/home-activity-dining-chair.glb",
        p(-8.6, hall_dy + 0.28, hall_z + 4.8),
        0.7,
        0.95,
    );
    batch.surface_box(
        p(-7.9, hall_dy + 0.88, hall_z + 4.2),
        Vec3::new(0.06, 1.15, 0.06),
        iron_black,
        Surface::Sheet,
    );
    batch.surface_oriented_box(
        p(-7.9, hall_dy + 1.46, hall_z + 4.2),
        Vec3::new(0.46, 0.34, 0.04),
        Quat::from_euler(EulerRot::YXZ, -0.7, -0.45, 0.0),
        linen_cream,
        Surface::UpperLimewash,
    );

    // Lavishly Set Candlelit Heritage Banquet Tables (`Stage 10`: Fine Dining Feast)!
    let ceramic_white = color([0.92, 0.90, 0.86], 1.0);
    let roast_glaze = color([0.46, 0.22, 0.12], 1.0);
    let wine_ruby = color([0.40, 0.07, 0.10], 1.0);
    for tz in [hall_z - 2.0, hall_z + 2.1] {
        batch.surface_box(
            p(-0.8, hall_dy + 0.82, tz),
            Vec3::new(10.8, 0.12, 1.35),
            timber_oak,
            Surface::Oak,
        );
        // Cream linen banquet runner across tabletop.
        batch.surface_box(
            p(-0.8, hall_dy + 0.90, tz),
            Vec3::new(10.4, 0.04, 0.66),
            linen_cream,
            Surface::UpperLimewash,
        );
        for leg_x in [-5.4_f32, -1.8, 1.8, 3.8] {
            batch.surface_box(
                p(leg_x, hall_dy + 0.40, tz),
                Vec3::new(0.22, 0.80, 1.10),
                timber_dark,
                Surface::Oak,
            );
        }
        // 3 Three-Arm Brass Candelabras with glowing warm flames + serving platters & wine decanters!
        for &cand_x in &[-3.8_f32, -0.8, 2.2] {
            batch.surface_box(
                p(cand_x, hall_dy + 1.12, tz),
                Vec3::new(0.08, 0.42, 0.08),
                bronze_aged,
                Surface::Sheet,
            );
            batch.surface_box(
                p(cand_x, hall_dy + 1.24, tz),
                Vec3::new(0.46, 0.06, 0.06),
                bronze_aged,
                Surface::Sheet,
            );
            for arm_dx in [-0.20_f32, 0.0, 0.20] {
                batch.surface_box(
                    p(cand_x + arm_dx, hall_dy + 1.36, tz),
                    Vec3::new(0.05, 0.18, 0.05),
                    linen_cream,
                    Surface::UpperLimewash,
                );
                bulbs.box_at(
                    p(cand_x + arm_dx, hall_dy + 1.50, tz),
                    Vec3::new(0.06, 0.10, 0.06),
                    fire_glow,
                );
            }
        }
        // Shared wooden feast platters (roast alpine venison, bread loaves) & ruby wine decanters!
        for &plat_x in &[-2.3_f32, 0.7] {
            batch.surface_box(
                p(plat_x, hall_dy + 0.95, tz),
                Vec3::new(0.68, 0.05, 0.42),
                timber_dark,
                Surface::Oak,
            );
            batch.surface_box(
                p(plat_x, hall_dy + 1.03, tz),
                Vec3::new(0.44, 0.12, 0.24),
                roast_glaze,
                Surface::RoofTile,
            );
            add_surface_frustum(
                batch,
                p(plat_x + 0.56, hall_dy + 0.92, tz),
                0.09,
                0.04,
                0.28,
                8,
                0.0,
                wine_ruby,
                Surface::FacadeGlass,
                true,
            );
        }
        for cx in [-4.5_f32, -2.5, -0.5, 1.5, 3.2] {
            // North & South place settings: porcelain plates + brass goblets!
            for &side_z in &[-0.42_f32, 0.42] {
                batch.surface_box(
                    p(cx, hall_dy + 0.94, tz + side_z),
                    Vec3::new(0.32, 0.03, 0.32),
                    ceramic_white,
                    Surface::Terrazzo,
                );
                add_surface_frustum(
                    batch,
                    p(cx + 0.22, hall_dy + 0.93, tz + side_z * 0.72),
                    0.05,
                    0.06,
                    0.16,
                    6,
                    0.0,
                    bronze_aged,
                    Surface::Sheet,
                    true,
                );
            }
            add_fixture(
                batch,
                "kits/models/home-activity-dining-chair.glb",
                p(cx, hall_dy + 0.04, tz - 1.02),
                0.0,
                1.0,
            );
            add_fixture(
                batch,
                "kits/models/home-activity-dining-chair.glb",
                p(cx, hall_dy + 0.04, tz + 1.02),
                std::f32::consts::PI,
                1.0,
            );
        }
    }
    // 3 Circular 12-Segment Wrought-Iron Wheel Chandeliers (NO square blocks!).
    for &cx in &[-5.5_f32, 0.0, 5.5] {
        let ch_y = hall_dy + 7.5;
        batch.surface_box(
            p(cx, hall_dy + 10.5, hall_z),
            Vec3::new(0.09, 6.0, 0.09),
            iron_black,
            Surface::Sheet,
        );
        let segs = 12usize;
        let ring_r = 1.35_f32;
        for i in 0..segs {
            let a = i as f32 * (TAU / segs as f32);
            let (s, c) = a.sin_cos();
            batch.surface_oriented_box(
                p(cx + ring_r * c, ch_y, hall_z + ring_r * s),
                Vec3::new(0.12, 0.16, 0.74),
                Quat::from_rotation_y(-a),
                iron_black,
                Surface::Sheet,
            );
            if i % 2 == 0 {
                bulbs.box_at(
                    p(cx + ring_r * c, ch_y + 0.24, hall_z + ring_r * s),
                    Vec3::new(0.16, 0.26, 0.16),
                    fire_glow,
                );
            }
        }
        lights.push(p(cx, ch_y - 0.6, hall_z));
    }

    // -------------------------------------------------------------------------
    // 6. ROCK-CUT UNDERCROFT VAULTED ALPINE THERMAL SPA (`L-2`, `Stage 8` `POOL_SPA`)
    // -------------------------------------------------------------------------
    let spa_x = -4.0_f32;
    let spa_z = -10.0_f32;
    let spa_w = 12.0_f32;
    let spa_d = 10.0_f32;
    let spa_h = 4.6_f32;
    // Flagstone spa deck + recessed glowing heated alpine turquoise mineral plunge pool!
    batch.surface_box(
        p(spa_x, spa_dy - 0.20, spa_z),
        Vec3::new(spa_w, 0.40, spa_d),
        flagstone,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        p(spa_x, spa_dy + 0.04, spa_z),
        Vec3::new(5.8, 0.08, 4.4),
        spa_water,
        Surface::PoolWater,
    );
    // Low stone pool coping curb.
    for side in [-1.0_f32, 1.0] {
        batch.surface_box(
            p(spa_x, spa_dy + 0.18, spa_z + side * 2.35),
            Vec3::new(6.4, 0.32, 0.34),
            stone_quoin,
            Surface::ResidentialLimestone,
        );
        batch.surface_box(
            p(spa_x + side * 3.05, spa_dy + 0.18, spa_z),
            Vec3::new(0.34, 0.32, 4.7),
            stone_quoin,
            Surface::ResidentialLimestone,
        );
    }
    // Vaulted rock-cut spa enclosure walls + pointed stone rib arches + cedar sauna benches!
    for side in [-1.0_f32, 1.0] {
        batch.surface_box(
            p(spa_x + side * (spa_w * 0.5), spa_dy + spa_h * 0.5, spa_z),
            Vec3::new(0.65, spa_h, spa_d),
            stone_damp,
            Surface::TowerDressedStone,
        );
        batch.surface_box(
            p(spa_x, spa_dy + spa_h * 0.5, spa_z + side * (spa_d * 0.5)),
            Vec3::new(spa_w, spa_h, 0.65),
            stone_damp,
            Surface::TowerDressedStone,
        );
    }
    batch.surface_box(
        p(spa_x, spa_dy + spa_h, spa_z),
        Vec3::new(spa_w, 0.45, spa_d),
        stone_damp,
        Surface::TowerDressedStone,
    );
    for dz in [-3.2_f32, 0.0, 3.2] {
        add_pointed_arch_ring(
            batch,
            p(spa_x, spa_dy + 2.4, spa_z + dz),
            spa_w - 1.2,
            2.0,
            0.55,
            0.42,
            true,
            stone_quoin,
            Surface::ResidentialLimestone,
        );
    }
    // Cedar sauna lounge benches + glowing copper basalt-stone sauna stove + timber bucket!
    for tier in 0..2 {
        batch.surface_box(
            p(
                spa_x - 0.8,
                spa_dy + 0.48 + tier as f32 * 0.44,
                spa_z - 3.7 - tier as f32 * 0.58,
            ),
            Vec3::new(5.6, 0.14, 0.54),
            cedar_sauna,
            Surface::Oak,
        );
    }
    // Glowing copper-clad basalt sauna stove beside the cedar tiers.
    add_surface_frustum(
        batch,
        p(spa_x + 2.8, spa_dy + 0.02, spa_z - 3.8),
        0.48,
        0.44,
        0.92,
        10,
        0.0,
        bronze_aged,
        Surface::Sheet,
        false,
    );
    bulbs.box_at(
        p(spa_x + 2.8, spa_dy + 0.98, spa_z - 3.8),
        Vec3::new(0.56, 0.16, 0.56),
        fire_glow,
    );
    // Sculpted granite alpine thermal spring fountain spout pouring a turquoise cascade into the pool!
    batch.surface_box(
        p(spa_x - 3.35, spa_dy + 0.95, spa_z),
        Vec3::new(0.65, 1.90, 1.25),
        stone_quoin,
        Surface::ResidentialLimestone,
    );
    batch.surface_box(
        p(spa_x - 2.95, spa_dy + 1.38, spa_z),
        Vec3::new(0.45, 0.14, 0.24),
        bronze_aged,
        Surface::Sheet,
    );
    batch.surface_box(
        p(spa_x - 2.68, spa_dy + 0.72, spa_z),
        Vec3::new(0.18, 1.32, 0.22),
        spa_water,
        Surface::PoolWater,
    );
    // Submerged limestone pool entry steps on East end of plunge pool.
    for st in 0..3 {
        batch.surface_box(
            p(
                spa_x + 2.55 - st as f32 * 0.34,
                spa_dy + 0.12 - st as f32 * 0.04,
                spa_z + 1.4,
            ),
            Vec3::new(0.32, 0.16, 1.2),
            stone_quoin,
            Surface::ResidentialLimestone,
        );
    }
    // 4 Timber Thermal Chaise Loungers with folded cream linen spa towels & bolsters!
    for &(lx, lz, yaw) in &[
        (spa_x + 4.45, spa_z - 1.3, -FRAC_PI_2),
        (spa_x + 4.45, spa_z + 1.3, -FRAC_PI_2),
        (spa_x - 1.4, spa_z + 3.65, 0.0),
        (spa_x + 1.4, spa_z + 3.65, 0.0),
    ] {
        let rot = Quat::from_rotation_y(yaw);
        batch.surface_oriented_box(
            p(lx, spa_dy + 0.32, lz),
            Vec3::new(0.76, 0.12, 1.72),
            rot,
            cedar_sauna,
            Surface::Oak,
        );
        batch.surface_oriented_box(
            p(lx, spa_dy + 0.42, lz),
            Vec3::new(0.68, 0.08, 1.58),
            rot,
            linen_cream,
            Surface::UpperLimewash,
        );
        // Angled backrest pillow bolster.
        let back_off = rot * Vec3::new(0.0, 0.56, 0.68);
        batch.surface_oriented_box(
            p(lx, spa_dy, lz) + back_off,
            Vec3::new(0.64, 0.22, 0.32),
            rot * Quat::from_rotation_x(-0.45),
            tapestry_oxblood,
            Surface::Carpet,
        );
    }
    // Herbal Tea & Citrus Carafe Refreshment Bar + Heated Towel Rack + Spa Greenery!
    add_fixture(
        batch,
        "kits/models/home-activity-trestle-table.glb",
        p(spa_x - 4.6, spa_dy + 0.02, spa_z + 2.8),
        FRAC_PI_2,
        0.85,
    );
    add_fixture(
        batch,
        "kits/models/service-carafe.glb",
        p(spa_x - 4.6, spa_dy + 0.80, spa_z + 2.6),
        0.2,
        1.05,
    );
    add_fixture(
        batch,
        "kits/models/bath124-towel-rack.glb",
        p(spa_x - 5.1, spa_dy + 0.02, spa_z - 2.6),
        FRAC_PI_2,
        1.05,
    );
    add_fixture(
        batch,
        "kits/models/houseplant-ficus.glb",
        p(spa_x - 4.8, spa_dy + 0.02, spa_z - 3.8),
        0.3,
        1.0,
    );
    add_fixture(
        batch,
        "kits/models/houseplant-bonsai.glb",
        p(spa_x - 4.6, spa_dy + 0.80, spa_z + 3.2),
        0.0,
        0.95,
    );
    add_fixture(
        batch,
        "kits/models/houseplant-snake.glb",
        p(spa_x + 4.8, spa_dy + 0.02, spa_z + 3.6),
        0.0,
        1.05,
    );
    // 4 Recessed Wall Candle Niches & Warm Indirect Amber Spa Lights!
    // Brushed Brass Alpine Thermal Spa placard positioned cleanly East of the stone spring pillar
    // and proud of North stone wall (`z = spa_z - 4.48`, ZERO occlusion or wall bleed!).
    batch.add_sign(
        DiegeticSign::new(
            p(spa_x + 0.65, spa_dy + 2.30, spa_z - 4.48),
            Quat::IDENTITY,
            2.7,
            0.84,
            SignStyle::BrushedBrass,
            [
                "ALPINE THERMAL GROTTO SPA",
                "MINERAL PLUNGE 38C | CEDAR SAUNA 85C",
                "QUIET SANCTUARY - HERBAL TEA & CITRUS",
            ],
        ),
    );
    for &(sx, sz) in &[
        (-5.4_f32, -1.6_f32),
        (-5.4, 1.6),
        (5.4, -1.6),
        (5.4, 1.6),
    ] {
        batch.surface_box(
            p(spa_x + sx, spa_dy + 1.85, spa_z + sz),
            Vec3::new(0.28, 0.72, 0.52),
            stone_quoin,
            Surface::ResidentialLimestone,
        );
        bulbs.box_at(
            p(spa_x + sx * 0.96, spa_dy + 1.82, spa_z + sz),
            Vec3::new(0.16, 0.28, 0.24),
            lantern_warm,
        );
    }
    lights.push(p(spa_x - 3.2, spa_dy + 2.4, spa_z));
    lights.push(p(spa_x + 3.2, spa_dy + 2.4, spa_z));
    lights.push(p(spa_x, spa_dy + 2.0, spa_z));
    lights.push(p(spa_x, spa_dy + 2.2, spa_z - 3.2));

    // -------------------------------------------------------------------------
    // 7. GLACIATED ALPINE SUMMIT KEEP, HOLLOW HERITAGE TOWER SUITE & BELL SPIRE (z = -34..-23)
    // -------------------------------------------------------------------------
    let keep_z = -29.0_f32;
    let keep_h = 24.5_f32;
    let suite_h = 4.9_f32;
    add_battered_prism(
        batch,
        p(0.0, hall_dy - 26.0, keep_z),
        24.5,
        19.5,
        18.2,
        13.8,
        26.4,
        stone_damp,
        Surface::TowerDressedStone,
    );
    // Lower Keep masonry shaft (`hall_dy .. suite_dy`) beneath the hollow Tower Suite!
    let lower_keep_h = (suite_dy - hall_dy).max(4.0);
    add_battered_prism(
        batch,
        p(0.0, hall_dy, keep_z),
        17.6,
        13.4,
        16.8,
        12.8,
        lower_keep_h,
        stone_mid,
        Surface::TowerDressedStone,
    );
    // Upper Keep masonry crown (`suite_dy + suite_h .. hall_dy + keep_h`) above the hollow Suite!
    let upper_keep_y = suite_dy + suite_h;
    let upper_keep_h = (hall_dy + keep_h - upper_keep_y).max(4.0);
    add_battered_prism(
        batch,
        p(0.0, upper_keep_y, keep_z),
        16.6,
        12.6,
        16.0,
        12.0,
        upper_keep_h,
        stone_mid,
        Surface::TowerDressedStone,
    );

    // TRUE HOLLOW Heritage Four-Poster Tower Suite (`L+3`, `Stages 6, 9, 12`) with warm oak floor,
    // limestone/oak interior walls, panoramic arched alpine windows, fireplace & luxury furnishings!
    let sw = 15.8_f32;
    let sd = 11.8_f32;
    let wall_t = 0.85_f32;
    let suite_plaster = color([0.84, 0.79, 0.70], 1.0);
    // Oak parquet suite floor & coffered ceiling slab.
    batch.surface_box(
        p(0.0, suite_dy - 0.16, keep_z),
        Vec3::new(sw, 0.32, sd),
        timber_oak,
        Surface::LivingParquet,
    );
    batch.surface_box(
        p(0.0, suite_dy + suite_h - 0.14, keep_z),
        Vec3::new(sw, 0.28, sd),
        timber_dark,
        Surface::Oak,
    );
    for beam_x in [-4.5_f32, 0.0, 4.5] {
        batch.surface_box(
            p(beam_x, suite_dy + suite_h - 0.36, keep_z),
            Vec3::new(0.28, 0.26, sd - 0.6),
            timber_dark,
            Surface::Oak,
        );
    }
    // North (`-Z`) & West (`-X`) enclosed warm-plaster suite walls + South/East panoramic windows!
    batch.surface_box(
        p(0.0, suite_dy + suite_h * 0.5, keep_z - sd * 0.5),
        Vec3::new(sw, suite_h, wall_t),
        suite_plaster,
        Surface::UpperLimewash,
    );
    batch.surface_box(
        p(-sw * 0.5, suite_dy + suite_h * 0.5, keep_z),
        Vec3::new(wall_t, suite_h, sd),
        suite_plaster,
        Surface::UpperLimewash,
    );
    // East wall with stone hearth fireplace & warm glowing firelight!
    batch.surface_box(
        p(sw * 0.5, suite_dy + suite_h * 0.5, keep_z),
        Vec3::new(wall_t, suite_h, sd),
        suite_plaster,
        Surface::UpperLimewash,
    );
    batch.surface_box(
        p(sw * 0.5 - 0.72, suite_dy + 1.35, keep_z - 0.4),
        Vec3::new(0.75, 2.70, 2.80),
        stone_quoin,
        Surface::ResidentialLimestone,
    );
    // Carved limestone suite fireplace mantlepiece, brass clock, candlesticks & alpine painting!
    // Brushed Brass Royal Tower Suite 401 heritage crest + woven alpine tapestries on North wall!
    batch.add_sign(
        DiegeticSign::new(
            p(0.8, suite_dy + 2.65, keep_z - sd * 0.5 + 0.52),
            Quat::IDENTITY,
            2.6,
            0.82,
            SignStyle::BrushedBrass,
            [
                "ROYAL TOWER SUITE 401",
                "FOUR-POSTER HERITAGE CHAMBER - 2140M",
            ],
        ),
    );
    // Rich woven wall tapestries dressing the cream plaster Tower Suite walls!
    batch.surface_box(
        p(-5.6, suite_dy + 2.45, keep_z - sd * 0.5 + 0.50),
        Vec3::new(1.55, 2.15, 0.06),
        tapestry_oxblood,
        Surface::Carpet,
    );
    batch.surface_box(
        p(-5.6, suite_dy + 2.45, keep_z - sd * 0.5 + 0.55),
        Vec3::new(0.26, 1.75, 0.03),
        bronze_aged,
        Surface::Sheet,
    );
    batch.surface_box(
        p(sw * 0.5 - 0.84, suite_dy + 2.68, keep_z - 0.4),
        Vec3::new(1.05, 0.14, 3.05),
        stone_quoin,
        Surface::ResidentialLimestone,
    );
    batch.surface_box(
        p(sw * 0.5 - 0.96, suite_dy + 2.92, keep_z - 0.4),
        Vec3::new(0.18, 0.32, 0.28),
        bronze_aged,
        Surface::Sheet,
    );
    for cz in [-1.15_f32, 0.35] {
        bulbs.box_at(
            p(sw * 0.5 - 0.96, suite_dy + 2.94, keep_z + cz),
            Vec3::new(0.08, 0.22, 0.08),
            fire_glow,
        );
    }
    add_fixture(
        batch,
        "kits/models/domestic76-bedroom-landscape.glb",
        p(sw * 0.5 - 0.62, suite_dy + 3.18, keep_z - 0.4),
        -FRAC_PI_2,
        1.25,
    );
    batch.surface_box(
        p(sw * 0.5 - 0.96, suite_dy + 0.78, keep_z - 0.4),
        Vec3::new(0.45, 1.35, 1.55),
        iron_black,
        Surface::Sheet,
    );
    bulbs.box_at(
        p(sw * 0.5 - 1.12, suite_dy + 0.55, keep_z - 0.4),
        Vec3::new(0.32, 0.55, 1.05),
        fire_glow,
    );
    // South panoramic alpine window wall (sill + glass mullions + stone lintel + velvet drapery!)
    let sz_wall = keep_z + sd * 0.5;
    batch.surface_box(
        p(0.0, suite_dy + 0.48, sz_wall),
        Vec3::new(sw, 0.96, wall_t),
        stone_mid,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        p(0.0, suite_dy + suite_h - 0.48, sz_wall),
        Vec3::new(sw, 0.96, wall_t),
        stone_mid,
        Surface::TowerDressedStone,
    );
    for px in [-7.2_f32, -2.8, 2.8, 7.2] {
        batch.surface_box(
            p(px, suite_dy + suite_h * 0.5, sz_wall),
            Vec3::new(1.15, suite_h, wall_t),
            stone_quoin,
            Surface::ResidentialLimestone,
        );
        // Floor-length oxblood velvet drapery panels framing the panoramic alpine windows!
        batch.surface_box(
            p(px, suite_dy + 2.25, sz_wall - 0.52),
            Vec3::new(0.66, 4.15, 0.14),
            tapestry_oxblood,
            Surface::Carpet,
        );
    }
    for gx in [-5.0_f32, 0.0, 5.0] {
        batch.surface_box(
            p(gx, suite_dy + 2.45, sz_wall),
            Vec3::new(3.6, 2.95, 0.12),
            stained_amber,
            Surface::FacadeGlass,
        );
    }
    // TRUE CARVED FOUR-POSTER CANOPY BED framing `guest-hotel-double-bed.glb` (headboard flush North)!
    let bed_c = Vec2::new(-2.4, keep_z - 2.6);
    add_fixture(
        batch,
        "kits/models/guest-hotel-double-bed.glb",
        p(bed_c.x, suite_dy + 0.02, bed_c.y),
        -FRAC_PI_2,
        1.14,
    );
    let post_hx = 1.26_f32;
    let post_hz = 1.38_f32;
    let canopy_h = 2.42_f32;
    for sx in [-1.0_f32, 1.0] {
        for sz in [-1.0_f32, 1.0] {
            // Turned dark-oak corner canopy post + draped oxblood velvet tie-back curtain!
            batch.surface_box(
                p(
                    bed_c.x + sx * post_hx,
                    suite_dy + canopy_h * 0.5,
                    bed_c.y + sz * post_hz,
                ),
                Vec3::new(0.13, canopy_h, 0.13),
                timber_dark,
                Surface::Oak,
            );
            batch.surface_box(
                p(
                    bed_c.x + sx * (post_hx + 0.02),
                    suite_dy + canopy_h * 0.52,
                    bed_c.y + sz * (post_hz - 0.14),
                ),
                Vec3::new(0.16, canopy_h - 0.32, 0.24),
                tapestry_oxblood,
                Surface::Carpet,
            );
        }
    }
    // Carved oak tester canopy cornice rails + cream linen valance!
    for sz in [-1.0_f32, 1.0] {
        batch.surface_box(
            p(bed_c.x, suite_dy + canopy_h, bed_c.y + sz * post_hz),
            Vec3::new(post_hx * 2.0 + 0.22, 0.16, 0.16),
            timber_dark,
            Surface::Oak,
        );
        batch.surface_box(
            p(bed_c.x, suite_dy + canopy_h - 0.18, bed_c.y + sz * post_hz),
            Vec3::new(post_hx * 2.0, 0.20, 0.08),
            linen_cream,
            Surface::UpperLimewash,
        );
    }
    for sx in [-1.0_f32, 1.0] {
        batch.surface_box(
            p(bed_c.x + sx * post_hx, suite_dy + canopy_h, bed_c.y),
            Vec3::new(0.16, 0.16, post_hz * 2.0 + 0.22),
            timber_dark,
            Surface::Oak,
        );
    }
    // Upholstered oxblood-velvet ottoman bench at the foot of the Four-Poster Bed!
    batch.surface_box(
        p(bed_c.x, suite_dy + 0.42, bed_c.y + 1.98),
        Vec3::new(1.75, 0.24, 0.54),
        tapestry_oxblood,
        Surface::Carpet,
    );
    for lx in [-0.72_f32, 0.72] {
        batch.surface_box(
            p(bed_c.x + lx, suite_dy + 0.18, bed_c.y + 1.98),
            Vec3::new(0.10, 0.34, 0.44),
            timber_dark,
            Surface::Oak,
        );
    }
    // Twin Nightstands + Warm Bedside Lamps on BOTH sides of the Four-Poster Bed!
    for &nx in &[bed_c.x - 1.95, bed_c.x + 1.95] {
        add_fixture(
            batch,
            "kits/models/bedroom136-nightstands.glb",
            p(nx, suite_dy + 0.02, bed_c.y - 0.35),
            0.0,
            1.0,
        );
        add_fixture(
            batch,
            "kits/models/domestic76-bedroom-nightstand-lamp.glb",
            p(nx, suite_dy + 0.62, bed_c.y - 0.35),
            0.0,
            1.0,
        );
    }
    // Fireside Reading Parlour (East half): layered kilim rug, twin armchairs, walnut table + wine, tall bookcase!
    add_fixture(
        batch,
        "kits/models/home-activity-rug-madder-kilim.glb",
        p(3.4, suite_dy + 0.03, keep_z - 0.2),
        0.0,
        1.45,
    );
    add_fixture(
        batch,
        "kits/models/home-activity-rug-sage-kilim.glb",
        p(-2.2, suite_dy + 0.02, keep_z + 0.8),
        0.0,
        1.40,
    );
    add_fixture(
        batch,
        "kits/models/focal-walnut-table.glb",
        p(3.3, suite_dy + 0.04, keep_z - 0.2),
        0.0,
        1.0,
    );
    add_fixture(
        batch,
        "kits/models/service-carafe.glb",
        p(3.2, suite_dy + 0.50, keep_z - 0.3),
        0.2,
        1.0,
    );
    add_fixture(
        batch,
        "kits/models/living-armchair.glb",
        p(2.4, suite_dy + 0.04, keep_z + 1.4),
        -2.5,
        1.05,
    );
    add_fixture(
        batch,
        "kits/models/living-armchair.glb",
        p(2.5, suite_dy + 0.04, keep_z - 1.8),
        -0.7,
        1.05,
    );
    add_fixture(
        batch,
        "kits/models/home-activity-bookcase.glb",
        p(3.8, suite_dy + 0.04, keep_z - 4.9),
        0.0,
        1.08,
    );
    add_fixture(
        batch,
        "kits/models/bedroom136-floor-lamps.glb",
        p(5.4, suite_dy + 0.04, keep_z - 3.6),
        0.0,
        1.08,
    );
    // Heritage Writing Desk, Dressing Wardrobe, Luggage & Potted Citrus/Ficus (West Bay)!
    add_fixture(
        batch,
        "kits/models/guest-writing-desk.glb",
        p(-6.3, suite_dy + 0.02, keep_z - 1.6),
        FRAC_PI_2,
        1.02,
    );
    add_fixture(
        batch,
        "kits/models/home-activity-desk-lamp.glb",
        p(-6.3, suite_dy + 0.78, keep_z - 2.0),
        0.3,
        1.0,
    );
    add_fixture(
        batch,
        "kits/models/home-activity-dining-chair.glb",
        p(-5.3, suite_dy + 0.02, keep_z - 1.6),
        -FRAC_PI_2,
        1.0,
    );
    add_fixture(
        batch,
        "kits/models/guest-wardrobe.glb",
        p(-6.4, suite_dy + 0.02, keep_z + 1.6),
        FRAC_PI_2,
        1.08,
    );
    add_fixture(
        batch,
        "kits/models/airport178-carry-on.glb",
        p(-5.1, suite_dy + 0.02, keep_z + 2.4),
        0.4,
        1.0,
    );
    add_fixture(
        batch,
        "kits/models/houseplant-orange.glb",
        p(-5.6, suite_dy + 0.02, keep_z + 4.3),
        0.0,
        1.05,
    );
    add_fixture(
        batch,
        "kits/models/houseplant-ficus.glb",
        p(5.8, suite_dy + 0.02, keep_z + 4.2),
        0.4,
        1.10,
    );
    // 6-Candle Circular Wrought-Iron Heritage Suite Chandelier + rich balanced fill lighting!
    let sch_y = suite_dy + suite_h - 1.05;
    batch.surface_box(
        p(0.2, suite_dy + suite_h - 0.55, keep_z),
        Vec3::new(0.08, 0.95, 0.08),
        iron_black,
        Surface::Sheet,
    );
    for ci in 0..6 {
        let a = ci as f32 * (TAU / 6.0);
        let (s, c) = a.sin_cos();
        batch.surface_oriented_box(
            p(0.2 + 0.78 * c, sch_y, keep_z + 0.78 * s),
            Vec3::new(0.08, 0.10, 0.84),
            Quat::from_rotation_y(-a),
            iron_black,
            Surface::Sheet,
        );
        bulbs.box_at(
            p(0.2 + 0.78 * c, sch_y + 0.18, keep_z + 0.78 * s),
            Vec3::new(0.11, 0.22, 0.11),
            lantern_warm,
        );
    }
    lights.push(p(0.2, suite_dy + 3.4, keep_z));
    lights.push(p(-3.5, suite_dy + 2.7, keep_z - 1.5));
    lights.push(p(3.8, suite_dy + 2.7, keep_z + 0.5));
    lights.push(p(-4.5, suite_dy + 2.5, keep_z + 2.4));

    // Recessed 12-Spoke Gothic Rose Window Wheel framed inside a pointed stone arch!
    let rose_c = p(0.0, hall_dy + 18.2, keep_z + 6.42);
    add_pointed_arch_ring(
        batch,
        p(0.0, hall_dy + 16.4, keep_z + 6.46),
        5.2,
        4.4,
        0.65,
        0.48,
        true,
        stone_quoin,
        Surface::ResidentialLimestone,
    );
    for spoke in 0..12 {
        let a = spoke as f32 * (TAU / 12.0);
        let (s, c) = a.sin_cos();
        let stagger = (spoke % 2) as f32 * 0.014;
        // Outer stone circular wheel ring segment (staggered depth -> zero coplanar shimmer).
        batch.surface_oriented_box(
            rose_c + Vec3::new(2.05 * c, 2.05 * s, 0.06),
            Vec3::new(0.28, 1.15, 0.34 + stagger),
            Quat::from_rotation_z(a),
            stone_quoin,
            Surface::ResidentialLimestone,
        );
        // Radiating stone tracery spoke.
        batch.surface_oriented_box(
            rose_c + Vec3::new(1.0 * c, 1.0 * s, 0.04),
            Vec3::new(2.0, 0.14, 0.24 + stagger),
            Quat::from_rotation_z(a),
            stone_warm,
            Surface::ResidentialLimestone,
        );
        // Stained glass wedge behind tracery.
        batch.surface_oriented_box(
            rose_c + Vec3::new(1.05 * c, 1.05 * s, -0.06 - stagger),
            Vec3::new(1.75, 0.85, 0.08),
            Quat::from_rotation_z(a),
            if spoke % 2 == 0 {
                stained_amber
            } else {
                stained_cobalt
            },
            Surface::FacadeGlass,
        );
    }
    // Carved central limestone rose-window hub boss cleanly capping spoke convergence!
    batch.surface_box(
        rose_c + Vec3::new(0.0, 0.0, 0.07),
        Vec3::new(0.62, 0.62, 0.32),
        stone_quoin,
        Surface::ResidentialLimestone,
    );

    // 4 Smooth Engaged Cylindrical Keep Corner Turrets + Roof-Mounted Central Summit Bell Spire!
    add_gothic_tower(
        batch,
        Vec2::new(-8.4, keep_z + 6.0),
        hall_dy,
        keep_h + 4.2,
        2.6,
        7.8,
        true,
    );
    add_gothic_tower(
        batch,
        Vec2::new(8.4, keep_z + 6.0),
        hall_dy,
        keep_h + 4.2,
        2.6,
        7.8,
        true,
    );
    add_gothic_tower(
        batch,
        Vec2::new(-8.4, keep_z - 6.0),
        hall_dy,
        keep_h + 4.2,
        2.6,
        7.8,
        true,
    );
    add_gothic_tower(
        batch,
        Vec2::new(8.4, keep_z - 6.0),
        hall_dy,
        keep_h + 4.2,
        2.6,
        7.8,
        true,
    );
    add_gothic_tower(
        batch,
        Vec2::new(0.0, keep_z),
        hall_dy + keep_h - 1.2,
        9.6,
        3.5,
        13.2,
        false,
    );
    add_crenellations(
        batch,
        p(-7.0, hall_dy + keep_h, keep_z + 5.8),
        p(7.0, hall_dy + keep_h, keep_z + 5.8),
        0.78,
        1.12,
        2.1,
    );
    add_lantern_brazier(
        batch,
        bulbs,
        lights,
        p(0.0, hall_dy + keep_h, keep_z + 4.5),
        true,
    );
}
