//! Tier-L0 regional megaproject rendering (Report 15 §3B / Phase 5 spike).
//!
//! Renders authoritative multi-chunk [`MegaStructurePlan`] crossings in Ring-0/1 once from
//! `plan.owner_chunk`, plus lightweight horizon silhouettes inside Ring-2 and Ring-3 distant LOD
//! cells so landmarks remain readable across kilometers without extra draw calls.

use super::{Batch, ChunkGeometry, Surface, Tint, color};
use bevy::prelude::*;
use worldgen::{
    ChunkCoord, Point,
    regional::{MegaKind, MegaStructurePlan, RegionalWorld},
};

fn span_beam(batch: &mut Batch, a: Vec3, b: Vec3, thickness_x: f32, thickness_z: f32, tint: Tint) {
    let delta = b - a;
    let len = delta.length();
    if len < 1e-3 {
        return;
    }
    let dir = delta / len;
    let rot = Quat::from_rotation_arc(Vec3::Y, dir);
    batch.oriented_box(
        (a + b) * 0.5,
        Vec3::new(thickness_x, len, thickness_z),
        rot,
        tint,
    );
}

#[inline]
fn camber_deck_y(plan: &MegaStructurePlan, along_s: f32) -> f32 {
    let half_l = (plan.length_m * 0.5).max(1.0);
    let u = (along_s / half_l).clamp(-1.0, 1.0);
    // Smooth parabolic shipping profile: full clearance at mid-span, grounded abutment entries.
    let arch = (1.0 - u * u).powf(0.78);
    plan.water_level_m + 0.55 + (plan.deck_clearance_m - 0.55) * arch
}

/// Emit high-craft modular Ring-0/1 geometry for any megaproject whose `owner_chunk == coord`.
pub(super) fn emit_chunk_megaprojects(
    geom: &mut ChunkGeometry,
    region: &RegionalWorld,
    coord: ChunkCoord,
) {
    if !region.features().megaprojects {
        return;
    }
    let origin = coord.origin();
    let ox = f64::from(origin.x);
    let oz = f64::from(origin.y);
    for plan in region.megaprojects_in_chunk(coord) {
        if plan.owner_chunk != coord {
            continue;
        }
        let local_anchor = Vec3::new(
            (f64::from(plan.anchor.x) - ox) as f32,
            0.0,
            (f64::from(plan.anchor.y) - oz) as f32,
        );
        match plan.kind {
            MegaKind::CableStayedCrossing => emit_cable_crossing_detail(geom, plan, local_anchor),
        }
    }
}

fn emit_cable_crossing_detail(geom: &mut ChunkGeometry, plan: &MegaStructurePlan, anchor: Vec3) {
    let rot = Quat::from_rotation_y(plan.yaw_rad as f32);
    let to_world = |local: Vec3| anchor + rot * local;

    let half_l = plan.length_m * 0.5;
    let half_w = plan.width_m * 0.5;
    let tower_s = plan.main_span_m * 0.5;
    let water_y = plan.water_level_m;
    let pylon_top_y = water_y + plan.deck_clearance_m + plan.pylon_height_m;

    let concrete_light = color([0.85, 0.84, 0.80], 1.0);
    let concrete_pier = color([0.62, 0.62, 0.60], 1.0);
    let steel_girder = color([0.66, 0.70, 0.75], 1.0);
    let steel_dark = color([0.27, 0.30, 0.35], 1.0);
    let asphalt_tint = color([0.38, 0.39, 0.41], 1.0);
    let walk_tint = color([0.81, 0.80, 0.76], 1.0);
    let cable_tint = color([0.92, 0.94, 0.97], 1.0);
    let stripe_gold = color([0.92, 0.74, 0.28], 1.0);
    let stripe_white = color([0.92, 0.93, 0.94], 1.0);
    let glass_tint = color([0.64, 0.80, 0.88], 1.0);
    let beacon_red = color([0.98, 0.16, 0.14], 1.0);
    let lamp_warm = color([1.0, 0.90, 0.66], 1.0);

    let batch = &mut geom.foundation;
    let road_w = half_w - 2.05; // twin carriageways flanking central barrier

    // 1. Segmented cambered aerodynamic box-girder deck, lanes, glass walkways & light masts.
    let segs: usize = 24;
    let ds = plan.length_m / segs as f32;
    for i in 0..segs {
        let s0 = -half_l + i as f32 * ds;
        let s1 = s0 + ds;
        let sm = 0.5 * (s0 + s1);
        let y0 = camber_deck_y(plan, s0);
        let y1 = camber_deck_y(plan, s1);
        let ym = 0.5 * (y0 + y1);
        let pitch = -(y1 - y0).atan2(ds);
        let seg_len = ds.hypot(y1 - y0) + 0.14;
        let seg_rot = rot * Quat::from_rotation_x(pitch);
        let up = seg_rot * Vec3::Y;

        // Tapered steel box girder spine & cantilevered deck soffit wings.
        batch.oriented_box(
            to_world(Vec3::new(0.0, ym - 0.92, sm)),
            Vec3::new(plan.width_m * 0.68, 1.38, seg_len),
            seg_rot,
            steel_girder,
        );
        batch.oriented_box(
            to_world(Vec3::new(0.0, ym - 0.22, sm)),
            Vec3::new(plan.width_m + 0.35, 0.44, seg_len),
            seg_rot,
            concrete_light,
        );
        // Sculpted outer steel wind-fairing trim strips.
        for side in [-1.0_f32, 1.0] {
            batch.oriented_box(
                to_world(Vec3::new(side * (half_w + 0.28), ym - 0.18, sm)),
                Vec3::new(0.42, 0.34, seg_len),
                seg_rot,
                steel_dark,
            );
        }
        // Asphalt roadway surface (projected face for crisp PBR micro-grain).
        let c0 = to_world(Vec3::new(-road_w, y0 + 0.03, s0));
        let c1 = to_world(Vec3::new(road_w, y0 + 0.03, s0));
        let c2 = to_world(Vec3::new(road_w, y1 + 0.03, s1));
        let c3 = to_world(Vec3::new(-road_w, y1 + 0.03, s1));
        batch.surface_face([c0, c1, c2, c3], asphalt_tint, Surface::Asphalt);

        // Central concrete barrier + double yellow lines + dashed lane markers.
        batch.oriented_box(
            to_world(Vec3::new(0.0, ym, sm)) + up * 0.42,
            Vec3::new(0.68, 0.84, seg_len),
            seg_rot,
            concrete_light,
        );
        for side in [-1.0_f32, 1.0] {
            batch.oriented_box(
                to_world(Vec3::new(side * 0.56, ym, sm)) + up * 0.055,
                Vec3::new(0.13, 0.025, seg_len),
                seg_rot,
                stripe_gold,
            );
            if i.is_multiple_of(2) {
                batch.oriented_box(
                    to_world(Vec3::new(side * (road_w * 0.52), ym, sm)) + up * 0.055,
                    Vec3::new(0.14, 0.025, seg_len * 0.52),
                    seg_rot,
                    stripe_white,
                );
            }
            // Cantilevered pedestrian overlook promenade + glass railing + stanchions.
            let walk_x = side * (road_w + 1.02);
            batch.oriented_box(
                to_world(Vec3::new(walk_x, ym, sm)) + up * 0.12,
                Vec3::new(1.96, 0.22, seg_len),
                seg_rot,
                walk_tint,
            );
            // Outer glass balustrade panel ribbon + steel handrail cap.
            let rail_x = side * (half_w - 0.06);
            let g0 = to_world(Vec3::new(rail_x, y0 + 0.28, s0));
            let g1 = to_world(Vec3::new(rail_x, y0 + 1.18, s0));
            let g2 = to_world(Vec3::new(rail_x, y1 + 1.18, s1));
            let g3 = to_world(Vec3::new(rail_x, y1 + 0.28, s1));
            batch.surface_face([g0, g1, g2, g3], glass_tint, Surface::DisplayGlass);
            batch.surface_face([g3, g2, g1, g0], glass_tint, Surface::DisplayGlass);
            batch.oriented_box(
                to_world(Vec3::new(rail_x, ym, sm)) + up * 1.21,
                Vec3::new(0.14, 0.09, seg_len),
                seg_rot,
                steel_dark,
            );
            batch.oriented_box(
                to_world(Vec3::new(rail_x, y0, s0)) + up * 0.72,
                Vec3::new(0.11, 1.08, 0.11),
                seg_rot,
                steel_dark,
            );
            // Repeating architectural deck lighting masts with warm diffuser bulbs.
            if i > 1 && i < segs - 1 && i.is_multiple_of(3) {
                let mast_base = to_world(Vec3::new(side * (road_w + 0.14), y0 + 0.2, s0));
                let mast_top = to_world(Vec3::new(side * (road_w + 0.14), y0 + 6.4, s0));
                let arm_tip = to_world(Vec3::new(side * (road_w - 1.35), y0 + 6.85, s0));
                span_beam(batch, mast_base, mast_top, 0.16, 0.16, steel_dark);
                span_beam(batch, mast_top, arm_tip, 0.12, 0.12, steel_dark);
                geom.lamp_bulbs.oriented_box(
                    arm_tip - Vec3::Y * 0.10,
                    Vec3::new(0.56, 0.14, 0.26),
                    rot,
                    lamp_warm,
                );
            }
        }
    }

    // 2. Massive battered concrete abutments anchoring both portal ramps cleanly to grade.
    for end_sign in [-1.0_f32, 1.0] {
        let s_end = end_sign * half_l;
        let y_end = camber_deck_y(plan, s_end);
        batch.oriented_box(
            to_world(Vec3::new(0.0, y_end - 2.6, s_end + end_sign * 3.4)),
            Vec3::new(plan.width_m + 2.4, 5.4, 7.6),
            rot,
            concrete_pier,
        );
        for side in [-1.0_f32, 1.0] {
            batch.oriented_box(
                to_world(Vec3::new(
                    side * (half_w + 1.15),
                    y_end - 1.4,
                    s_end + end_sign * 6.8,
                )),
                Vec3::new(0.95, 3.8, 7.8),
                rot,
                concrete_light,
            );
        }
    }

    // 3. Twin sculpted inverted-Y / A-frame concrete pylons, caissons with icebreakers & stay fans.
    let cables_per_wing: usize = 10;
    for p_sign in [-1.0_f32, 1.0] {
        let ps = p_sign * tower_s;
        let deck_at_p = camber_deck_y(plan, ps);
        let merge_y = deck_at_p + plan.pylon_height_m * 0.68;
        let strut_hi_y = deck_at_p + plan.pylon_height_m * 0.44;
        let caisson_top_y = water_y + 2.1;

        // Concrete caisson pile-cap foundation with pointed upstream/downstream icebreaker noses.
        batch.oriented_box(
            to_world(Vec3::new(0.0, water_y - 2.2, ps)),
            Vec3::new(plan.width_m + 7.2, 8.6, 8.8),
            rot,
            concrete_pier,
        );
        let ice_rot = rot * Quat::from_rotation_y(std::f32::consts::FRAC_PI_4);
        for side in [-1.0_f32, 1.0] {
            batch.oriented_box(
                to_world(Vec3::new(side * (half_w + 3.6), water_y - 2.2, ps)),
                Vec3::new(6.1, 8.4, 6.1),
                ice_rot,
                concrete_pier,
            );
        }
        // Horizontal lower portal girder carrying bridge deck bearings.
        batch.oriented_box(
            to_world(Vec3::new(0.0, deck_at_p - 2.25, ps)),
            Vec3::new(plan.width_m + 3.8, 2.25, 3.4),
            rot,
            concrete_light,
        );
        // Sculpted inclined A-frame legs (lower splayed foundation -> deck -> apex merge).
        for side in [-1.0_f32, 1.0] {
            let foot = to_world(Vec3::new(side * (half_w + 2.25), caisson_top_y - 0.6, ps));
            let knee = to_world(Vec3::new(side * (half_w + 1.18), deck_at_p - 0.8, ps));
            let apex = to_world(Vec3::new(side * 1.18, merge_y, ps));
            span_beam(batch, foot, knee, 2.85, 3.85, concrete_light);
            span_beam(batch, knee, apex, 2.25, 3.25, concrete_light);
        }
        // Upper architectural portal cross-tie strut.
        let t_hi = (strut_hi_y - (deck_at_p - 0.8)) / (merge_y - (deck_at_p - 0.8));
        let half_hi = (half_w + 1.18) * (1.0 - t_hi) + 1.18 * t_hi;
        batch.oriented_box(
            to_world(Vec3::new(0.0, strut_hi_y, ps)),
            Vec3::new(half_hi * 2.0 + 0.6, 2.15, 2.65),
            rot,
            concrete_light,
        );
        // Upper monolithic vertical cable-saddle tower head & dark recessed anchor faces.
        let spire_h = pylon_top_y - merge_y + 1.4;
        let spire_mid = (pylon_top_y + merge_y - 1.4) * 0.5;
        batch.oriented_box(
            to_world(Vec3::new(0.0, spire_mid, ps)),
            Vec3::new(3.65, spire_h, 3.45),
            rot,
            concrete_light,
        );
        batch.oriented_box(
            to_world(Vec3::new(0.0, spire_mid + 0.4, ps)),
            Vec3::new(3.82, spire_h * 0.82, 2.15),
            rot,
            steel_dark,
        );
        // Crown chamfer cap, stainless lightning finial & red aviation obstruction beacon.
        batch.oriented_box(
            to_world(Vec3::new(0.0, pylon_top_y + 0.65, ps)),
            Vec3::new(3.05, 1.3, 2.85),
            rot,
            steel_girder,
        );
        batch.oriented_box(
            to_world(Vec3::new(0.0, pylon_top_y + 3.6, ps)),
            Vec3::new(0.28, 5.2, 0.28),
            rot,
            cable_tint,
        );
        batch.oriented_box(
            to_world(Vec3::new(0.0, pylon_top_y + 6.35, ps)),
            Vec3::new(0.88, 0.88, 0.88),
            rot,
            beacon_red,
        );
        geom.lamp_bulbs.oriented_box(
            to_world(Vec3::new(0.0, pylon_top_y + 6.45, ps)),
            Vec3::new(0.96, 0.64, 0.96),
            rot,
            beacon_red,
        );

        // Twin semi-harp stay-cable fans anchoring upper spire sockets to deck edge blisters.
        for wing in [-1.0_f32, 1.0] {
            let max_reach = if wing * p_sign < 0.0 {
                plan.main_span_m * 0.465
            } else {
                (half_l - tower_s) * 0.88
            };
            let min_reach = 8.5_f32.min(max_reach * 0.25);
            for ci in 0..cables_per_wing {
                let frac = ci as f32 / (cables_per_wing - 1).max(1) as f32;
                let deck_s = ps + wing * (min_reach + (max_reach - min_reach) * frac);
                let anchor_y = camber_deck_y(plan, deck_s) + 0.05;
                let saddle_y = merge_y + 1.0 + (pylon_top_y - merge_y - 2.0) * frac;
                for side in [-1.0_f32, 1.0] {
                    let top_pt = to_world(Vec3::new(side * 1.38, saddle_y, ps + wing * 1.12));
                    let bot_pt = to_world(Vec3::new(side * (half_w + 0.16), anchor_y, deck_s));
                    span_beam(batch, top_pt, bot_pt, 0.15, 0.15, cable_tint);
                    // Cylindrical-style white steel deck anchor blister.
                    span_beam(
                        batch,
                        bot_pt,
                        bot_pt.lerp(top_pt, 0.055),
                        0.34,
                        0.34,
                        steel_girder,
                    );
                }
            }
        }
    }
}

/// Lightweight Ring-2 / Ring-3 horizon beacon silhouette merged directly into distant LOD cells
/// so megaproject towers, deck spans, and red aviation crowns anchor views across kilometers.
pub(super) fn emit_distant_megaprojects(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    cell_end: Point,
    excluded_chunks: &[ChunkCoord],
) {
    if !region.features().megaprojects {
        return;
    }
    for plan in region.megaprojects() {
        if plan.anchor.x < cell_origin.x
            || plan.anchor.x >= cell_end.x
            || plan.anchor.y < cell_origin.y
            || plan.anchor.y >= cell_end.y
            || excluded_chunks.contains(&plan.owner_chunk)
        {
            continue;
        }
        let anchor = Vec3::new(
            (plan.anchor.x - cell_origin.x) as f32,
            0.0,
            (plan.anchor.y - cell_origin.y) as f32,
        );
        let rot = Quat::from_rotation_y(plan.yaw_rad as f32);
        let to_world = |local: Vec3| anchor + rot * local;
        let half_l = plan.length_m * 0.5;
        let half_w = plan.width_m * 0.5;
        let tower_s = plan.main_span_m * 0.5;
        let pylon_top_y = plan.water_level_m + plan.deck_clearance_m + plan.pylon_height_m;
        let pylon_tint = color([0.84, 0.84, 0.81], 1.0);
        let deck_tint = color([0.52, 0.55, 0.60], 1.0);
        let cable_tint = color([0.88, 0.91, 0.94], 1.0);
        let beacon_red = color([0.98, 0.18, 0.15], 1.0);

        for i in 0..6 {
            let s0 = -half_l + (i as f32 / 6.0) * plan.length_m;
            let s1 = -half_l + ((i + 1) as f32 / 6.0) * plan.length_m;
            let a = to_world(Vec3::new(0.0, camber_deck_y(plan, s0), s0));
            let b = to_world(Vec3::new(0.0, camber_deck_y(plan, s1), s1));
            span_beam(batch, a, b, plan.width_m, 2.0, deck_tint);
        }
        for p_sign in [-1.0_f32, 1.0] {
            let ps = p_sign * tower_s;
            let merge_y = camber_deck_y(plan, ps) + plan.pylon_height_m * 0.68;
            for side in [-1.0_f32, 1.0] {
                let foot = to_world(Vec3::new(
                    side * (half_w + 1.8),
                    plan.water_level_m - 2.0,
                    ps,
                ));
                let apex = to_world(Vec3::new(side * 1.1, merge_y, ps));
                span_beam(batch, foot, apex, 2.6, 3.2, pylon_tint);
            }
            let spire_h = pylon_top_y - merge_y + 1.5;
            batch.oriented_box(
                to_world(Vec3::new(0.0, (pylon_top_y + merge_y) * 0.5, ps)),
                Vec3::new(3.8, spire_h, 3.6),
                rot,
                pylon_tint,
            );
            batch.oriented_box(
                to_world(Vec3::new(0.0, pylon_top_y + 3.2, ps)),
                Vec3::new(1.8, 1.8, 1.8),
                rot,
                beacon_red,
            );
            for wing in [-1.0_f32, 1.0] {
                let far_s =
                    (ps + wing * plan.main_span_m * 0.44).clamp(-half_l + 6.0, half_l - 6.0);
                for side in [-1.0_f32, 1.0] {
                    span_beam(
                        batch,
                        to_world(Vec3::new(side * 1.2, pylon_top_y - 1.5, ps)),
                        to_world(Vec3::new(side * half_w, camber_deck_y(plan, far_s), far_s)),
                        0.42,
                        0.42,
                        cable_tint,
                    );
                }
            }
        }
    }
}
