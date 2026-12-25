//! Tier-L0 regional megaproject rendering (Report 15 §3B / Phase 5 spike).
//!
//! Renders authoritative multi-chunk [`MegaStructurePlan`] crossings in Ring-0/1 once from
//! `plan.owner_chunk`, plus lightweight horizon silhouettes inside Ring-2 and Ring-3 distant LOD
//! cells so landmarks remain readable across kilometers without extra draw calls.

use super::signage::{DiegeticSign, SignStyle};
use super::{
    Batch, ChunkGeometry, Surface, Tint, chunk::BuiltPiece, color, facade::BuildingGeometry,
    surfaces::SurfaceProjection, work_block,
};
use bevy::prelude::*;
use worldgen::{
    ChunkCoord, Point,
    regional::{MegaKind, MegaStructurePlan, RegionalWorld},
};

/// Emit an oriented box with face-aligned orthonormal [`SurfaceProjection`] UV/tangent bases on
/// all 6 faces so rotated bridge piers, abutments, wing walls, deck slabs, and pylons project
/// crisp, undistorted architectural stone and concrete PBR courses at any bridge yaw.
fn projected_surface_oriented_box(
    batch: &mut Batch,
    center: Vec3,
    size: Vec3,
    rotate: Quat,
    tint: Tint,
    surface: Surface,
) {
    let half = size * 0.5;
    let at = |x, y, z| center + rotate * (Vec3::new(x, y, z) * half);
    let lower = [
        at(-1.0, -1.0, -1.0),
        at(-1.0, -1.0, 1.0),
        at(1.0, -1.0, 1.0),
        at(1.0, -1.0, -1.0),
    ];
    let upper = lower.map(|p| p + rotate * Vec3::Y * size.y);
    let axis_x = (rotate * Vec3::X).normalize_or_zero();
    let axis_y = (rotate * Vec3::Y).normalize_or_zero();
    let axis_z = (rotate * Vec3::Z).normalize_or_zero();

    batch.projected_surface_face(
        upper,
        tint,
        surface,
        SurfaceProjection {
            origin: upper[0],
            u: axis_x,
            v: axis_z,
        },
    );
    let bottom = [lower[3], lower[2], lower[1], lower[0]];
    batch.projected_surface_face(
        bottom,
        tint,
        surface,
        SurfaceProjection {
            origin: bottom[0],
            u: -axis_x,
            v: axis_z,
        },
    );
    for i in 0..4 {
        let next = (i + 1) % 4;
        let corners = [lower[i], lower[next], upper[next], upper[i]];
        let u = (lower[next] - lower[i]).normalize_or_zero();
        batch.projected_surface_face(
            corners,
            tint,
            surface,
            SurfaceProjection {
                origin: upper[i],
                u,
                v: -axis_y,
            },
        );
    }
}

fn span_beam_surface(
    batch: &mut Batch,
    a: Vec3,
    b: Vec3,
    thickness_x: f32,
    thickness_z: f32,
    tint: Tint,
    surface: Surface,
) {
    let delta = b - a;
    let len = delta.length();
    if len < 1e-3 {
        return;
    }
    let dir = delta / len;
    let rot = Quat::from_rotation_arc(Vec3::Y, dir);
    projected_surface_oriented_box(
        batch,
        (a + b) * 0.5,
        Vec3::new(thickness_x, len, thickness_z),
        rot,
        tint,
        surface,
    );
}

fn span_beam(batch: &mut Batch, a: Vec3, b: Vec3, thickness_x: f32, thickness_z: f32, tint: Tint) {
    span_beam_surface(batch, a, b, thickness_x, thickness_z, tint, Surface::Sheet);
}

#[inline]
pub(crate) fn camber_deck_y(plan: &MegaStructurePlan, along_s: f32) -> f32 {
    let half_l = (plan.length_m * 0.5).max(1.0);
    let u = (along_s / half_l).clamp(-1.0, 1.0);
    // Smooth parabolic shipping profile: full clearance at mid-span, grounded abutment entries.
    let arch = (1.0 - u * u).powf(0.78);
    plan.water_level_m + 0.55 + (plan.deck_clearance_m - 0.55) * arch
}

/// Axis-aligned bounding box in a [`MegaKind::CableStayedCrossing`]'s bridge-local frame
/// (`x` = lateral across deck, `y` = world elevation metres, `z` = longitudinal `along_s` along span).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BridgeLocalAabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl BridgeLocalAabb {
    #[inline]
    pub(crate) fn from_center_size(center: Vec3, size: Vec3) -> Self {
        let half = size * 0.5;
        Self {
            min: center - half,
            max: center + half,
        }
    }

    #[inline]
    pub(crate) fn contains_padded(&self, local: Vec3, margin: f32) -> bool {
        let m = margin.max(0.0);
        local.x >= self.min.x - m
            && local.x <= self.max.x + m
            && local.y >= self.min.y - m
            && local.y <= self.max.y + m
            && local.z >= self.min.z - m
            && local.z <= self.max.z + m
    }
}

/// Transform world coordinates `(wx, wy, wz)` into [`MegaKind::CableStayedCrossing`] bridge-local
/// coordinates `(lateral_x, world_y, along_s)`.
#[inline]
pub(crate) fn cable_stayed_crossing_world_to_local(
    plan: &MegaStructurePlan,
    wx: f64,
    wy: f32,
    wz: f64,
) -> Vec3 {
    let dx = wx - f64::from(plan.anchor.x);
    let dz = wz - f64::from(plan.anchor.y);
    let sin_y = plan.yaw_rad.sin();
    let cos_y = plan.yaw_rad.cos();
    let lateral = (dx * cos_y - dz * sin_y) as f32;
    let along_s = (dx * sin_y + dz * cos_y) as f32;
    Vec3::new(lateral, wy, along_s)
}

/// Transform [`MegaKind::CableStayedCrossing`] bridge-local coordinates `(lateral_x, world_y, along_s)`
/// back into world coordinates `[wx, wy, wz]`.
#[inline]
pub(crate) fn cable_stayed_crossing_local_to_world(
    plan: &MegaStructurePlan,
    local: Vec3,
) -> [f64; 3] {
    let sin_y = plan.yaw_rad.sin();
    let cos_y = plan.yaw_rad.cos();
    let lx = f64::from(local.x);
    let ls = f64::from(local.z);
    [
        f64::from(plan.anchor.x) + lx * cos_y + ls * sin_y,
        f64::from(local.y),
        f64::from(plan.anchor.y) - lx * sin_y + ls * cos_y,
    ]
}

/// Exact solid masonry/concrete obstacle AABBs (pylon caissons, A-frame concrete legs, upper
/// cable-saddle spires, cross-tie struts, abutment wing walls, portal corner pilasters, and the
/// central concrete median barrier) in [`MegaKind::CableStayedCrossing`] bridge-local coordinates.
pub(crate) fn cable_stayed_crossing_solid_local_aabbs(
    plan: &MegaStructurePlan,
) -> Vec<BridgeLocalAabb> {
    if plan.kind != MegaKind::CableStayedCrossing {
        return Vec::new();
    }
    let half_l = (plan.length_m * 0.5).max(1.0);
    let half_w = (plan.width_m * 0.5).max(1.0);
    let tower_s = plan.main_span_m * 0.5;
    let water_y = plan.water_level_m;
    let pylon_top_y = water_y + plan.deck_clearance_m + plan.pylon_height_m;
    let mut aabbs = Vec::with_capacity(48);

    // 1. Twin inverted-Y / A-frame concrete pylons & caissons (`s = +-tower_s`).
    for p_sign in [-1.0_f32, 1.0] {
        let ps = p_sign * tower_s;
        let deck_at_p = camber_deck_y(plan, ps);
        let merge_y = deck_at_p + plan.pylon_height_m * 0.68;
        let strut_hi_y = deck_at_p + plan.pylon_height_m * 0.44;
        let caisson_top_y = water_y + 2.1;

        // Pile-cap caisson + upstream/downstream icebreaker noses.
        aabbs.push(BridgeLocalAabb::from_center_size(
            Vec3::new(0.0, water_y - 2.2, ps),
            Vec3::new(plan.width_m + 13.4, 8.8, 9.4),
        ));
        // Lower horizontal portal bearing girder beneath deck.
        aabbs.push(BridgeLocalAabb::from_center_size(
            Vec3::new(0.0, deck_at_p - 2.25, ps),
            Vec3::new(plan.width_m + 3.8, 2.25, 3.4),
        ));
        // Inclined A-frame concrete legs (subdivided into tight vertical bands matching the slant).
        for side in [-1.0_f32, 1.0] {
            let foot = Vec3::new(side * (half_w + 2.25), caisson_top_y - 0.6, ps);
            let knee = Vec3::new(side * (half_w + 1.18), deck_at_p - 0.8, ps);
            let apex = Vec3::new(side * 1.18, merge_y, ps);
            // Lower splayed leg (`foot -> knee`, cross-section `2.85 x 3.85 m`).
            let lo_min_x = foot.x.min(knee.x) - 1.50;
            let lo_max_x = foot.x.max(knee.x) + 1.50;
            aabbs.push(BridgeLocalAabb {
                min: Vec3::new(lo_min_x, foot.y.min(knee.y) - 0.2, ps - 2.0),
                max: Vec3::new(lo_max_x, foot.y.max(knee.y) + 0.3, ps + 2.0),
            });
            // Upper inward-leaning A-frame leg (`knee -> apex`, cross-section `2.25 x 3.25 m`).
            let bands: usize = 6;
            for b in 0..bands {
                let t0 = b as f32 / bands as f32;
                let t1 = (b + 1) as f32 / bands as f32;
                let p0 = knee.lerp(apex, t0);
                let p1 = knee.lerp(apex, t1);
                aabbs.push(BridgeLocalAabb {
                    min: Vec3::new(p0.x.min(p1.x) - 1.25, p0.y.min(p1.y) - 0.15, ps - 1.70),
                    max: Vec3::new(p0.x.max(p1.x) + 1.25, p0.y.max(p1.y) + 0.15, ps + 1.70),
                });
            }
        }
        // Upper architectural portal cross-tie strut.
        let t_hi = ((strut_hi_y - (deck_at_p - 0.8)) / (merge_y - (deck_at_p - 0.8)).max(1.0))
            .clamp(0.0, 1.0);
        let half_hi = (half_w + 1.18) * (1.0 - t_hi) + 1.18 * t_hi;
        aabbs.push(BridgeLocalAabb::from_center_size(
            Vec3::new(0.0, strut_hi_y, ps),
            Vec3::new(half_hi * 2.0 + 0.6, 2.15, 2.65),
        ));
        // Upper monolithic vertical cable-saddle tower head.
        let spire_h = (pylon_top_y - merge_y + 1.4).max(1.0);
        let spire_mid = (pylon_top_y + merge_y - 1.4) * 0.5;
        aabbs.push(BridgeLocalAabb::from_center_size(
            Vec3::new(0.0, spire_mid, ps),
            Vec3::new(3.9, spire_h + 1.4, 3.6),
        ));
    }

    // 2. End abutment wing walls & stone corner pilasters (`s = +-half_l`).
    for end_sign in [-1.0_f32, 1.0] {
        let s_end = end_sign * half_l;
        let y_end = camber_deck_y(plan, s_end);
        for side in [-1.0_f32, 1.0] {
            aabbs.push(BridgeLocalAabb::from_center_size(
                Vec3::new(side * (half_w + 1.15), y_end - 1.4, s_end + end_sign * 6.8),
                Vec3::new(0.95, 3.8, 7.8),
            ));
            aabbs.push(BridgeLocalAabb::from_center_size(
                Vec3::new(
                    side * (half_w + 1.25),
                    y_end - 1.05,
                    s_end + end_sign * 0.85,
                ),
                Vec3::new(1.25, 4.4, 1.45),
            ));
        }
    }

    // 3. Central roadway concrete median barrier (`x in [-0.34, +0.34]`, height `+0.84 m` above deck).
    let max_deck_y = camber_deck_y(plan, 0.0);
    let min_deck_y = camber_deck_y(plan, half_l);
    aabbs.push(BridgeLocalAabb {
        min: Vec3::new(-0.36, min_deck_y, -half_l),
        max: Vec3::new(0.36, max_deck_y + 0.86, half_l),
    });

    aabbs
}

/// Returns `true` when world point `(wx, wy, wz)` intersects any solid pylon, pier, abutment
/// pilaster/wing wall, or median barrier AABB of a [`MegaKind::CableStayedCrossing`].
pub(crate) fn cable_stayed_crossing_point_hits_solid(
    plan: &MegaStructurePlan,
    wx: f64,
    wy: f32,
    wz: f64,
    margin: f32,
) -> bool {
    if plan.kind != MegaKind::CableStayedCrossing {
        return false;
    }
    let local = cable_stayed_crossing_world_to_local(plan, wx, wy, wz);
    let half_l = plan.length_m * 0.5 + 14.0;
    let half_w = plan.width_m * 0.5 + 10.0;
    if local.z.abs() > half_l || local.x.abs() > half_w {
        return false;
    }
    cable_stayed_crossing_solid_local_aabbs(plan)
        .iter()
        .any(|aabb| aabb.contains_padded(local, margin))
}

/// Open pedestrian promenade spawn & initial ArchViz camera framing on a [`MegaKind::CableStayedCrossing`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CableCrossingViewpoint {
    pub spawn_tile: Point,
    pub stand_world: [f64; 3],
    pub camera_eye_world: [f64; 3],
    pub camera_yaw_rad: f32,
    pub camera_pitch_rad: f32,
}

/// Compute a guaranteed-unoccluded pedestrian walkway / approach deck spawn point and initial
/// ArchViz camera pose aimed along the cable-stayed span toward the towers, stay-cable fans,
/// and river, strictly clear of every pylon, pier, abutment pilaster, and median barrier AABB.
pub(crate) fn cable_stayed_crossing_open_viewpoint(
    plan: &MegaStructurePlan,
) -> Option<CableCrossingViewpoint> {
    if plan.kind != MegaKind::CableStayedCrossing {
        return None;
    }
    let half_l = (plan.length_m * 0.5).max(12.0);
    let half_w = (plan.width_m * 0.5).max(4.0);
    let tower_s = plan.main_span_m * 0.5;
    let road_w = (half_w - 2.05).max(1.0);
    // Center of the cantilevered +X pedestrian overlook promenade (width 1.96 m, clear of
    // roadway lanes, lighting masts at `road_w + 0.14`, and glass balustrade at `half_w - 0.06`).
    let walk_x = (road_w + 1.05).min(half_w - 0.72);
    let approach_len = (half_l - tower_s).max(0.0);
    let aabbs = cable_stayed_crossing_solid_local_aabbs(plan);
    let hits_any =
        |local: Vec3, margin: f32| aabbs.iter().any(|b| b.contains_padded(local, margin));

    // Candidate longitudinal `s` positions along the near approach deck (preferred, framing
    // both soaring A-frame towers and stay fans ahead) with fallback onto the open main span.
    let mut candidate_s = Vec::with_capacity(8);
    if approach_len >= 12.0 {
        let mid_approach = -(tower_s + (approach_len * 0.52).clamp(9.0, approach_len - 4.0));
        candidate_s.push(mid_approach);
        candidate_s.push(-(tower_s + (approach_len * 0.35).clamp(7.0, approach_len - 3.5)));
        candidate_s.push(-(half_l - 6.5));
    }
    if tower_s >= 16.0 {
        candidate_s.push(-(tower_s - 12.0).max(4.0));
    }
    candidate_s.push(0.0);

    let mut chosen_s = candidate_s[0];
    let mut chosen_x = walk_x;
    let mut chosen_eye_s = chosen_s - 3.0;
    'search: for &lat_x in &[walk_x, -walk_x, road_w * 0.55] {
        for &s_stand in &candidate_s {
            let s_eye = (s_stand - 3.0).max(-half_l + 2.5);
            let y_stand = camber_deck_y(plan, s_stand) + 0.23;
            let y_eye = camber_deck_y(plan, s_eye) + 0.23 + 1.65;
            let clear = !hits_any(Vec3::new(lat_x, y_stand + 0.90, s_stand), 0.55)
                && !hits_any(Vec3::new(lat_x, y_stand + 1.55, s_stand), 0.55)
                && !hits_any(Vec3::new(lat_x, y_eye, s_eye), 0.55)
                && !hits_any(
                    Vec3::new(
                        lat_x,
                        0.5 * (y_eye + y_stand + 1.55),
                        0.5 * (s_eye + s_stand),
                    ),
                    0.45,
                );
            if clear {
                chosen_x = lat_x;
                chosen_s = s_stand;
                chosen_eye_s = s_eye;
                break 'search;
            }
        }
    }

    let stand_y = camber_deck_y(plan, chosen_s) + 0.23;
    let ideal_world =
        cable_stayed_crossing_local_to_world(plan, Vec3::new(chosen_x, stand_y, chosen_s));
    let base_pt = Point::new(ideal_world[0].round() as i32, ideal_world[2].round() as i32);

    // Pick the nearest integer tile on the covered bridge deck that stays strictly outside all
    // solid pylon/abutment/barrier AABBs so `Sandbox::from_region_at` spawns on walkable `Bridge`.
    let mut spawn_tile = base_pt;
    let mut best_score = f64::INFINITY;
    for dz in -3..=3_i32 {
        for dx in -3..=3_i32 {
            let cand = Point::new(base_pt.x + dx, base_pt.y + dz);
            if !plan.covers_bridge_deck(cand) {
                continue;
            }
            let loc = cable_stayed_crossing_world_to_local(
                plan,
                f64::from(cand.x),
                stand_y,
                f64::from(cand.y),
            );
            let cy = camber_deck_y(plan, loc.z) + if loc.x.abs() > road_w { 0.23 } else { 0.03 };
            if hits_any(Vec3::new(loc.x, cy + 0.90, loc.z), 0.55)
                || hits_any(Vec3::new(loc.x, cy + 1.55, loc.z), 0.55)
            {
                continue;
            }
            let d2 = (f64::from(cand.x) - ideal_world[0]).powi(2)
                + (f64::from(cand.y) - ideal_world[2]).powi(2);
            if d2 < best_score {
                best_score = d2;
                spawn_tile = cand;
            }
        }
    }

    let stand_loc = cable_stayed_crossing_world_to_local(
        plan,
        f64::from(spawn_tile.x),
        stand_y,
        f64::from(spawn_tile.y),
    );
    let actual_stand_y = camber_deck_y(plan, stand_loc.z)
        + if stand_loc.x.abs() > road_w {
            0.23
        } else {
            0.03
        };
    let stand_world = [
        f64::from(spawn_tile.x),
        f64::from(actual_stand_y),
        f64::from(spawn_tile.y),
    ];

    // Place the ArchViz camera eye on the open pedestrian promenade behind the observer,
    // aimed cleanly down the span toward the near A-frame tower, stay cables, and river.
    let eye_local_x = chosen_x;
    let eye_local_s = chosen_eye_s.min(stand_loc.z - 2.6).max(-half_l + 2.2);
    let eye_local_y = camber_deck_y(plan, eye_local_s) + 0.23 + 1.65;
    let camera_eye_world = cable_stayed_crossing_local_to_world(
        plan,
        Vec3::new(eye_local_x, eye_local_y, eye_local_s),
    );

    // Aim along `+s` toward the centerline mid-span / upper near tower silhouette so both towers,
    // radiating stay-cable fans, cambered deck, and river valley frame majestically.
    let aim_s = if eye_local_s < -tower_s {
        (-tower_s + 14.0).min(0.0)
    } else {
        (eye_local_s + 48.0).min(tower_s)
    };
    let aim_y = camber_deck_y(plan, aim_s) + (plan.pylon_height_m * 0.24).clamp(5.0, 11.5);
    let aim_world = cable_stayed_crossing_local_to_world(plan, Vec3::new(0.0, aim_y, aim_s));
    let dx = (aim_world[0] - camera_eye_world[0]) as f32;
    let dy = (aim_world[1] - camera_eye_world[1]) as f32;
    let dz = (aim_world[2] - camera_eye_world[2]) as f32;
    let horiz = dx.hypot(dz).max(1.0);
    let camera_yaw_rad = (-dx).atan2(-dz);
    let camera_pitch_rad = (dy / horiz).atan().clamp(-0.18, 0.22);

    Some(CableCrossingViewpoint {
        spawn_tile,
        stand_world,
        camera_eye_world,
        camera_yaw_rad,
        camera_pitch_rad,
    })
}

/// Sample the walkable top surface elevation (`m`) of a [`MegaKind::CableStayedCrossing`]
/// (cambered roadway deck, cantilevered pedestrian walkways, abutment entry pads, and graded
/// portal approach ramps) at world coordinates `(wx, wz)`.
pub(crate) fn cable_stayed_crossing_surface_y(
    plan: &MegaStructurePlan,
    wx: f64,
    wz: f64,
    base_terrain_y: f32,
) -> Option<f32> {
    if plan.kind != MegaKind::CableStayedCrossing {
        return None;
    }
    let half_l = (plan.length_m * 0.5).max(1.0);
    let half_w = (plan.width_m * 0.5).max(1.0);
    let dx = wx - f64::from(plan.anchor.x);
    let dz = wz - f64::from(plan.anchor.y);
    let sin_y = plan.yaw_rad.sin();
    let cos_y = plan.yaw_rad.cos();
    let along_s = (dx * sin_y + dz * cos_y) as f32;
    let lateral = (dx * cos_y - dz * sin_y).abs() as f32;
    let abs_s = along_s.abs();

    let abutment_end = half_l + 7.2;
    let ramp_end = abutment_end + 4.8;
    if abs_s > ramp_end {
        return None;
    }
    let road_w = (half_w - 2.05).max(1.0);
    if abs_s <= half_l {
        if lateral > half_w + 0.35 {
            return None;
        }
        let deck = camber_deck_y(plan, along_s);
        let surface_offset = if lateral > road_w { 0.23 } else { 0.03 };
        return Some(deck + surface_offset);
    }
    if lateral > half_w + 1.25 {
        return None;
    }
    let y_end = camber_deck_y(plan, half_l) + 0.10;
    if abs_s <= abutment_end {
        Some(y_end)
    } else {
        let t = ((abs_s - abutment_end) / (ramp_end - abutment_end)).clamp(0.0, 1.0);
        let grade = base_terrain_y.min(y_end);
        Some(y_end + (grade - y_end) * t)
    }
}

/// Emit high-craft modular Ring-0/1 geometry for any megaproject whose `owner_chunk == coord`.
/// Enclosed engineering wonders (`GrandCentralStation`, `CathedralCistern`) emit cutaway-tagged
/// exterior/interior [`BuiltPiece::Building`] shells keyed on `plan.anchor`.
pub(super) fn emit_chunk_megaprojects(
    geom: &mut ChunkGeometry,
    pieces: &mut Vec<BuiltPiece>,
    region: &RegionalWorld,
    coord: ChunkCoord,
    has_live: bool,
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
            MegaKind::GrandCentralStation => {
                let mut bg = build_grand_central_station(plan, local_anchor);
                bg.prebuild(has_live, origin);
                pieces.push(BuiltPiece::Building {
                    building: plan.anchor,
                    geometry: Box::new(bg),
                    work_address: None,
                    carton_link: None,
                    preserves: None,
                });
            }
            MegaKind::CathedralCistern => {
                let mut bg = build_cathedral_cistern(plan, local_anchor);
                bg.prebuild(has_live, origin);
                pieces.push(BuiltPiece::Building {
                    building: plan.anchor,
                    geometry: Box::new(bg),
                    work_address: None,
                    carton_link: None,
                    preserves: None,
                });
            }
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
    let concrete_pier = color([0.74, 0.72, 0.68], 1.0);
    let steel_girder = color([0.66, 0.70, 0.75], 1.0);
    let steel_dark = color([0.27, 0.30, 0.35], 1.0);
    let asphalt_tint = color([0.22, 0.23, 0.25], 1.0);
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

        // Tapered steel box girder spine & cantilevered concrete deck soffit wings.
        projected_surface_oriented_box(
            batch,
            to_world(Vec3::new(0.0, ym - 0.92, sm)),
            Vec3::new(plan.width_m * 0.68, 1.38, seg_len),
            seg_rot,
            steel_girder,
            Surface::Sheet,
        );
        projected_surface_oriented_box(
            batch,
            to_world(Vec3::new(0.0, ym - 0.22, sm)),
            Vec3::new(plan.width_m + 0.35, 0.44, seg_len),
            seg_rot,
            concrete_light,
            Surface::Concrete,
        );
        // Sculpted outer steel wind-fairing trim strips.
        for side in [-1.0_f32, 1.0] {
            projected_surface_oriented_box(
                batch,
                to_world(Vec3::new(side * (half_w + 0.28), ym - 0.18, sm)),
                Vec3::new(0.42, 0.34, seg_len),
                seg_rot,
                steel_dark,
                Surface::Sheet,
            );
        }
        // Asphalt roadway surface (CCW upward normal + span-aligned UV projection).
        let c0 = to_world(Vec3::new(-road_w, y0 + 0.03, s0));
        let c1 = to_world(Vec3::new(road_w, y0 + 0.03, s0));
        let c2 = to_world(Vec3::new(road_w, y1 + 0.03, s1));
        let c3 = to_world(Vec3::new(-road_w, y1 + 0.03, s1));
        batch.projected_surface_face(
            [c0, c3, c2, c1],
            asphalt_tint,
            Surface::Asphalt,
            SurfaceProjection {
                origin: c0,
                u: (seg_rot * Vec3::X).normalize_or_zero(),
                v: (seg_rot * Vec3::Z).normalize_or_zero(),
            },
        );

        // Central concrete barrier + double yellow lines + dashed lane markers.
        projected_surface_oriented_box(
            batch,
            to_world(Vec3::new(0.0, ym, sm)) + up * 0.42,
            Vec3::new(0.68, 0.84, seg_len),
            seg_rot,
            concrete_light,
            Surface::Concrete,
        );
        for side in [-1.0_f32, 1.0] {
            projected_surface_oriented_box(
                batch,
                to_world(Vec3::new(side * 0.56, ym, sm)) + up * 0.055,
                Vec3::new(0.13, 0.025, seg_len),
                seg_rot,
                stripe_gold,
                Surface::UpperLimewash,
            );
            if i.is_multiple_of(2) {
                projected_surface_oriented_box(
                    batch,
                    to_world(Vec3::new(side * (road_w * 0.52), ym, sm)) + up * 0.055,
                    Vec3::new(0.14, 0.025, seg_len * 0.52),
                    seg_rot,
                    stripe_white,
                    Surface::UpperLimewash,
                );
            }
            // Cantilevered pedestrian overlook promenade + glass railing + stanchions.
            let walk_x = side * (road_w + 1.02);
            projected_surface_oriented_box(
                batch,
                to_world(Vec3::new(walk_x, ym, sm)) + up * 0.12,
                Vec3::new(1.96, 0.22, seg_len),
                seg_rot,
                walk_tint,
                Surface::Terrazzo,
            );
            // Outer glass balustrade panel ribbon + steel handrail cap.
            let rail_x = side * (half_w - 0.06);
            let g0 = to_world(Vec3::new(rail_x, y0 + 0.28, s0));
            let g1 = to_world(Vec3::new(rail_x, y0 + 1.18, s0));
            let g2 = to_world(Vec3::new(rail_x, y1 + 1.18, s1));
            let g3 = to_world(Vec3::new(rail_x, y1 + 0.28, s1));
            batch.surface_face([g0, g1, g2, g3], glass_tint, Surface::DisplayGlass);
            batch.surface_face([g3, g2, g1, g0], glass_tint, Surface::DisplayGlass);
            projected_surface_oriented_box(
                batch,
                to_world(Vec3::new(rail_x, ym, sm)) + up * 1.21,
                Vec3::new(0.14, 0.09, seg_len),
                seg_rot,
                steel_dark,
                Surface::Sheet,
            );
            projected_surface_oriented_box(
                batch,
                to_world(Vec3::new(rail_x, y0, s0)) + up * 0.72,
                Vec3::new(0.11, 1.08, 0.11),
                seg_rot,
                steel_dark,
                Surface::Sheet,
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

    // 2. Massive battered dressed-stone abutments anchoring both portal ramps cleanly to grade,
    //    with face-aligned `SurfaceProjection`, limestone cornice coping, and articulated pilasters.
    for end_sign in [-1.0_f32, 1.0] {
        let s_end = end_sign * half_l;
        let y_end = camber_deck_y(plan, s_end);
        projected_surface_oriented_box(
            batch,
            to_world(Vec3::new(0.0, y_end - 2.6, s_end + end_sign * 3.4)),
            Vec3::new(plan.width_m + 2.4, 5.4, 7.6),
            rot,
            concrete_pier,
            Surface::TowerDressedStone,
        );
        // Architectural cornice coping ledge crowning the dressed-stone abutment walls.
        projected_surface_oriented_box(
            batch,
            to_world(Vec3::new(0.0, y_end - 0.10, s_end + end_sign * 3.4)),
            Vec3::new(plan.width_m + 2.85, 0.38, 7.95),
            rot,
            concrete_light,
            Surface::Concrete,
        );
        for side in [-1.0_f32, 1.0] {
            projected_surface_oriented_box(
                batch,
                to_world(Vec3::new(
                    side * (half_w + 1.15),
                    y_end - 1.4,
                    s_end + end_sign * 6.8,
                )),
                Vec3::new(0.95, 3.8, 7.8),
                rot,
                concrete_light,
                Surface::Concrete,
            );
            // Articulated stone corner pilaster pier flanking each portal entry.
            projected_surface_oriented_box(
                batch,
                to_world(Vec3::new(
                    side * (half_w + 1.25),
                    y_end - 1.05,
                    s_end + end_sign * 0.85,
                )),
                Vec3::new(1.25, 4.4, 1.45),
                rot,
                concrete_light,
                Surface::TowerDressedStone,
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
        projected_surface_oriented_box(
            batch,
            to_world(Vec3::new(0.0, water_y - 2.2, ps)),
            Vec3::new(plan.width_m + 7.2, 8.6, 8.8),
            rot,
            concrete_pier,
            Surface::TowerDressedStone,
        );
        projected_surface_oriented_box(
            batch,
            to_world(Vec3::new(0.0, caisson_top_y - 0.15, ps)),
            Vec3::new(plan.width_m + 7.7, 0.55, 9.3),
            rot,
            concrete_light,
            Surface::Concrete,
        );
        let ice_rot = rot * Quat::from_rotation_y(std::f32::consts::FRAC_PI_4);
        for side in [-1.0_f32, 1.0] {
            projected_surface_oriented_box(
                batch,
                to_world(Vec3::new(side * (half_w + 3.6), water_y - 2.2, ps)),
                Vec3::new(6.1, 8.4, 6.1),
                ice_rot,
                concrete_pier,
                Surface::TowerDressedStone,
            );
        }
        // Horizontal lower portal girder carrying bridge deck bearings.
        projected_surface_oriented_box(
            batch,
            to_world(Vec3::new(0.0, deck_at_p - 2.25, ps)),
            Vec3::new(plan.width_m + 3.8, 2.25, 3.4),
            rot,
            concrete_light,
            Surface::Concrete,
        );
        // Sculpted inclined A-frame concrete legs (lower splayed foundation -> deck -> apex merge).
        for side in [-1.0_f32, 1.0] {
            let foot = to_world(Vec3::new(side * (half_w + 2.25), caisson_top_y - 0.6, ps));
            let knee = to_world(Vec3::new(side * (half_w + 1.18), deck_at_p - 0.8, ps));
            let apex = to_world(Vec3::new(side * 1.18, merge_y, ps));
            span_beam_surface(
                batch,
                foot,
                knee,
                2.85,
                3.85,
                concrete_light,
                Surface::Concrete,
            );
            span_beam_surface(
                batch,
                knee,
                apex,
                2.25,
                3.25,
                concrete_light,
                Surface::Concrete,
            );
        }
        // Upper architectural portal cross-tie strut.
        let t_hi = (strut_hi_y - (deck_at_p - 0.8)) / (merge_y - (deck_at_p - 0.8));
        let half_hi = (half_w + 1.18) * (1.0 - t_hi) + 1.18 * t_hi;
        projected_surface_oriented_box(
            batch,
            to_world(Vec3::new(0.0, strut_hi_y, ps)),
            Vec3::new(half_hi * 2.0 + 0.6, 2.15, 2.65),
            rot,
            concrete_light,
            Surface::Concrete,
        );
        // Upper monolithic vertical cable-saddle tower head & dark recessed anchor faces.
        let spire_h = pylon_top_y - merge_y + 1.4;
        let spire_mid = (pylon_top_y + merge_y - 1.4) * 0.5;
        projected_surface_oriented_box(
            batch,
            to_world(Vec3::new(0.0, spire_mid, ps)),
            Vec3::new(3.65, spire_h, 3.45),
            rot,
            concrete_light,
            Surface::Concrete,
        );
        projected_surface_oriented_box(
            batch,
            to_world(Vec3::new(0.0, spire_mid + 0.4, ps)),
            Vec3::new(3.82, spire_h * 0.82, 2.15),
            rot,
            steel_dark,
            Surface::Sheet,
        );
        // Crown chamfer cap, stainless lightning finial & red aviation obstruction beacon.
        projected_surface_oriented_box(
            batch,
            to_world(Vec3::new(0.0, pylon_top_y + 0.65, ps)),
            Vec3::new(3.05, 1.3, 2.85),
            rot,
            steel_girder,
            Surface::Sheet,
        );
        projected_surface_oriented_box(
            batch,
            to_world(Vec3::new(0.0, pylon_top_y + 3.6, ps)),
            Vec3::new(0.28, 5.2, 0.28),
            rot,
            cable_tint,
            Surface::Sheet,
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
        match plan.kind {
            MegaKind::GrandCentralStation => {
                let y = plan.water_level_m;
                let limestone = color([0.82, 0.78, 0.71], 1.0);
                let iron = color([0.23, 0.26, 0.30], 1.0);
                let glass = color([0.66, 0.79, 0.86], 1.0);
                batch.surface_box(
                    anchor + Vec3::new(-32.0, y + 8.5, 0.0),
                    Vec3::new(18.0, 17.0, 46.0),
                    limestone,
                    Surface::TowerDressedStone,
                );
                batch.surface_box(
                    anchor + Vec3::new(8.0, y + 8.0, 0.0),
                    Vec3::new(66.0, 16.0, 42.0),
                    iron,
                    Surface::Sheet,
                );
                batch.surface_box(
                    anchor + Vec3::new(8.0, y + 17.5, 0.0),
                    Vec3::new(64.0, 4.5, 24.0),
                    glass,
                    Surface::FacadeGlass,
                );
                continue;
            }
            MegaKind::CathedralCistern => {
                let y = plan.water_level_m;
                let turf = color([0.42, 0.53, 0.31], 1.0);
                let conc = color([0.70, 0.70, 0.67], 1.0);
                batch.surface_box(
                    anchor + Vec3::new(0.0, y + 0.9, 0.0),
                    Vec3::new(74.0, 1.8, 42.0),
                    turf,
                    Surface::Grass,
                );
                batch.surface_box(
                    anchor + Vec3::new(-18.0, y + 6.5, -8.0),
                    Vec3::new(14.0, 10.5, 10.0),
                    conc,
                    Surface::Concrete,
                );
                continue;
            }
            MegaKind::CableStayedCrossing => {}
        }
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
            batch.surface_oriented_box(
                to_world(Vec3::new(0.0, (pylon_top_y + merge_y) * 0.5, ps)),
                Vec3::new(3.8, spire_h, 3.6),
                rot,
                pylon_tint,
                Surface::Concrete,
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

/// *Cathedral of Transit* (`84 × 46 m`, Report 15 §3B / Phase 5): Beaux-Arts limestone headhouse,
/// 6-rib parabolic steel-and-glass vaulted train shed, recessed dual ballasted rail beds, sleek
/// 4-car silver-navy express commuter consist, procedural amber/ivory split-flap departure gantry
/// board, oiled-oak mezzanine café gallery & twin escalators modeled on `hotel_escalator.rs`.
fn build_grand_central_station(plan: &MegaStructurePlan, anchor: Vec3) -> BuildingGeometry {
    let mut bg = BuildingGeometry::default();
    let y0 = plan.water_level_m;
    let base = anchor + Vec3::Y * y0;
    let half_x = plan.width_m * 0.5; // 42 m
    let half_z = plan.length_m * 0.5; // 23 m

    let limestone = color([0.84, 0.80, 0.72], 1.0);
    let stone_trim = color([0.72, 0.68, 0.60], 1.0);
    let plinth = color([0.56, 0.55, 0.52], 1.0);
    let terrazzo_a = color([0.88, 0.85, 0.79], 1.0);
    let terrazzo_b = color([0.75, 0.72, 0.66], 1.0);
    let iron = color([0.19, 0.22, 0.26], 1.0);
    let steel = color([0.58, 0.62, 0.67], 1.0);
    let zinc = color([0.36, 0.41, 0.44], 1.0);
    let glass = color([0.66, 0.81, 0.88], 1.0);
    let brass = color([0.83, 0.67, 0.34], 1.0);
    let bronze = color([0.30, 0.25, 0.19], 1.0);
    let oak = color([0.68, 0.50, 0.31], 1.0);
    let walnut = color([0.37, 0.25, 0.16], 1.0);
    let ballast = color([0.38, 0.36, 0.34], 1.0);
    let safety_amber = color([0.92, 0.73, 0.22], 1.0);
    let train_silver = color([0.83, 0.85, 0.88], 1.0);
    let train_navy = color([0.16, 0.24, 0.39], 1.0);
    let train_glass = color([0.14, 0.19, 0.25], 1.0);
    let lamp_warm = color([1.0, 0.90, 0.66], 1.0);
    let flap_board = color([0.11, 0.12, 0.14], 1.0);
    let flap_ivory = color([0.93, 0.90, 0.81], 1.0);
    let flap_amber = color([0.96, 0.76, 0.28], 1.0);
    let asphalt = color([0.30, 0.31, 0.33], 1.0);
    let poche = color([0.14, 0.15, 0.17], 1.0);

    let emit_concourse_and_trains = |b: &mut Batch| {
        // Broad stone plinth, apron border & checkered terrazzo concourse (`-42..-12 m`).
        b.surface_box(
            base + Vec3::new(0.0, 0.08, 0.0),
            Vec3::new(plan.width_m + 4.0, 0.16, plan.length_m + 4.0),
            plinth,
            Surface::TowerDressedStone,
        );
        for ix in 0..8 {
            for iz in 0..10 {
                let cx = -half_x + 2.0 + ix as f32 * 4.0;
                let cz = -half_z + 2.3 + iz as f32 * 4.4;
                let tint = if (ix + iz) % 2 == 0 {
                    terrazzo_a
                } else {
                    terrazzo_b
                };
                b.surface_box(
                    base + Vec3::new(cx, 0.22, cz),
                    Vec3::new(3.96, 0.14, 4.36),
                    tint,
                    Surface::Concrete,
                );
            }
        }
        // Central sculptural circular-octagonal bronze & marble ticket kiosk (`x = -26, z = 1`).
        b.surface_box(
            base + Vec3::new(-26.0, 0.78, 1.0),
            Vec3::new(5.8, 1.06, 5.8),
            walnut,
            Surface::Oak,
        );
        b.surface_box(
            base + Vec3::new(-26.0, 1.36, 1.0),
            Vec3::new(6.3, 0.16, 6.3),
            terrazzo_a,
            Surface::Terrazzo,
        );
        for sx in [-2.3_f32, 2.3] {
            for sz in [-2.3_f32, 2.3] {
                b.surface_box(
                    base + Vec3::new(-26.0 + sx, 2.85, 1.0 + sz),
                    Vec3::new(0.24, 2.95, 0.24),
                    brass,
                    Surface::Sheet,
                );
            }
        }
        b.surface_box(
            base + Vec3::new(-26.0, 4.38, 1.0),
            Vec3::new(6.1, 0.36, 6.1),
            bronze,
            Surface::Concrete,
        );
        b.surface_box(
            base + Vec3::new(-26.0, 5.32, 1.0),
            Vec3::new(1.55, 1.55, 1.55),
            brass,
            Surface::Sheet,
        );
        b.surface_box(
            base + Vec3::new(-26.0, 5.32, 1.0),
            Vec3::new(1.66, 1.15, 1.15),
            flap_ivory,
            Surface::UpperLimewash,
        );
        b.surface_box(
            base + Vec3::new(-26.0, 5.32, 1.0),
            Vec3::new(1.15, 1.15, 1.66),
            flap_ivory,
            Surface::UpperLimewash,
        );

        // Warm oak waiting benches arranged cleanly along the concourse axis.
        for bz in [-10.0_f32, -4.5, 7.0, 12.5] {
            for bx in [-33.5_f32, -18.5] {
                b.surface_box(
                    base + Vec3::new(bx, 0.56, bz),
                    Vec3::new(0.85, 0.14, 3.6),
                    oak,
                    Surface::Oak,
                );
                b.surface_box(
                    base + Vec3::new(bx, 0.88, bz),
                    Vec3::new(0.14, 0.54, 3.6),
                    oak,
                    Surface::Oak,
                );
                for lz in [-1.4_f32, 1.4] {
                    b.surface_box(
                        base + Vec3::new(bx, 0.38, bz + lz),
                        Vec3::new(0.72, 0.26, 0.16),
                        iron,
                        Surface::Sheet,
                    );
                }
            }
        }

        // Three long terrazzo island/side platforms (`x = -11..+41 m`) with yellow tactile edging.
        for &(pz, pw) in &[(-16.5_f32, 8.6_f32), (0.0, 9.4), (16.5, 8.6)] {
            b.surface_box(
                base + Vec3::new(15.0, 0.58, pz),
                Vec3::new(52.0, 0.88, pw),
                terrazzo_a,
                Surface::Terrazzo,
            );
            b.surface_box(
                base + Vec3::new(15.0, 1.04, pz),
                Vec3::new(52.0, 0.05, pw - 1.4),
                terrazzo_b,
                Surface::Terrazzo,
            );
            for side in [-1.0_f32, 1.0] {
                let edge_z = pz + side * (pw * 0.5 - 0.38);
                if edge_z.abs() < half_z - 1.5 {
                    b.surface_box(
                        base + Vec3::new(15.0, 1.06, edge_z),
                        Vec3::new(51.6, 0.04, 0.42),
                        safety_amber,
                        Surface::Concrete,
                    );
                }
            }
            for px in [-2.0_f32, 11.0, 24.0, 35.0] {
                b.surface_box(
                    base + Vec3::new(px, 2.75, pz),
                    Vec3::new(0.24, 3.4, 0.24),
                    iron,
                    Surface::Sheet,
                );
                b.box_at(
                    base + Vec3::new(px, 4.48, pz),
                    Vec3::new(0.64, 0.42, 0.64),
                    lamp_warm,
                );
                b.surface_box(
                    base + Vec3::new(px + 4.2, 1.32, pz),
                    Vec3::new(3.2, 0.52, 0.92),
                    oak,
                    Surface::Oak,
                );
            }
        }

        // Dual recessed ballasted rail beds (`z = -8.45` and `z = +8.45`) with sleepers, twin rails & buffer stops.
        for &tz in &[-8.45_f32, 8.45] {
            b.surface_box(
                base + Vec3::new(15.0, 0.20, tz),
                Vec3::new(52.5, 0.16, 7.3),
                ballast,
                Surface::Concrete,
            );
            let mut tx = -10.4_f32;
            while tx < 41.0 {
                b.surface_box(
                    base + Vec3::new(tx, 0.30, tz),
                    Vec3::new(0.22, 0.10, 2.55),
                    bronze,
                    Surface::Concrete,
                );
                tx += 0.95;
            }
            for rz in [-0.74_f32, 0.74] {
                b.surface_box(
                    base + Vec3::new(15.2, 0.39, tz + rz),
                    Vec3::new(52.2, 0.12, 0.12),
                    steel,
                    Surface::Sheet,
                );
            }
            // Buffer stop beam facing concourse end (`x = -10.5`).
            b.surface_box(
                base + Vec3::new(-10.3, 0.96, tz),
                Vec3::new(0.65, 1.15, 2.35),
                safety_amber,
                Surface::Concrete,
            );
        }

        // Sleek 3-car silver-and-navy regional express commuter consist berthed on north track (`z = -8.45`).
        for ci in 0..3usize {
            let cx = -1.2 + ci as f32 * 14.8;
            let car_len = 13.8_f32;
            let tz = -8.45_f32;
            b.surface_box(
                base + Vec3::new(cx, 0.88, tz),
                Vec3::new(car_len - 1.2, 0.66, 2.68),
                iron,
                Surface::Sheet,
            );
            b.surface_box(
                base + Vec3::new(cx, 2.36, tz),
                Vec3::new(car_len, 2.38, 3.04),
                train_silver,
                Surface::Concrete,
            );
            b.surface_box(
                base + Vec3::new(cx, 1.54, tz),
                Vec3::new(car_len + 0.04, 0.48, 3.08),
                train_navy,
                Surface::Concrete,
            );
            b.surface_box(
                base + Vec3::new(cx, 3.36, tz),
                Vec3::new(car_len + 0.04, 0.28, 3.06),
                train_navy,
                Surface::Concrete,
            );
            b.surface_box(
                base + Vec3::new(cx, 2.54, tz),
                Vec3::new(car_len - 0.6, 0.94, 3.10),
                train_glass,
                Surface::FacadeGlass,
            );
            // Warm glowing interior stripe mullions & doors.
            for wx in [-4.8_f32, -2.4, 0.0, 2.4, 4.8] {
                b.surface_box(
                    base + Vec3::new(cx + wx, 2.54, tz),
                    Vec3::new(0.24, 0.98, 3.13),
                    train_silver,
                    Surface::Concrete,
                );
            }
            b.surface_box(
                base + Vec3::new(cx, 3.74, tz),
                Vec3::new(6.8, 0.34, 1.95),
                steel,
                Surface::Sheet,
            );
            if ci == 0 {
                // Aerodynamic chamfered nose cone facing concourse + twin warm headlamps.
                b.surface_box(
                    base + Vec3::new(cx - car_len * 0.5 - 0.65, 2.02, tz),
                    Vec3::new(1.45, 1.72, 2.90),
                    train_navy,
                    Surface::Concrete,
                );
                b.box_at(
                    base + Vec3::new(cx - car_len * 0.5 - 1.38, 1.58, tz - 0.82),
                    Vec3::new(0.16, 0.32, 0.42),
                    lamp_warm,
                );
                b.box_at(
                    base + Vec3::new(cx - car_len * 0.5 - 1.38, 1.58, tz + 0.82),
                    Vec3::new(0.16, 0.32, 0.42),
                    lamp_warm,
                );
            }
            if ci == 1 {
                // Raised diamond pantograph touching overhead contact wire.
                span_beam(
                    b,
                    base + Vec3::new(cx - 0.6, 3.9, tz),
                    base + Vec3::new(cx + 0.7, 5.2, tz),
                    0.08,
                    0.08,
                    iron,
                );
                span_beam(
                    b,
                    base + Vec3::new(cx + 0.7, 5.2, tz),
                    base + Vec3::new(cx - 0.1, 6.25, tz),
                    0.08,
                    0.08,
                    iron,
                );
                b.surface_box(
                    base + Vec3::new(cx - 0.1, 6.32, tz),
                    Vec3::new(0.16, 0.08, 1.75),
                    brass,
                    Surface::Sheet,
                );
            }
        }
        // Second arriving nose car peeking onto south track (`z = +8.45`).
        for ci in 0..2usize {
            let cx = 14.2 + ci as f32 * 14.8;
            let tz = 8.45_f32;
            b.surface_box(
                base + Vec3::new(cx, 0.88, tz),
                Vec3::new(12.6, 0.66, 2.68),
                iron,
                Surface::Sheet,
            );
            b.surface_box(
                base + Vec3::new(cx, 2.36, tz),
                Vec3::new(13.8, 2.38, 3.04),
                train_silver,
                Surface::Concrete,
            );
            b.surface_box(
                base + Vec3::new(cx, 1.54, tz),
                Vec3::new(13.84, 0.48, 3.08),
                color([0.58, 0.21, 0.18], 1.0),
                Surface::Concrete,
            );
            b.surface_box(
                base + Vec3::new(cx, 2.54, tz),
                Vec3::new(13.2, 0.94, 3.10),
                train_glass,
                Surface::FacadeGlass,
            );
        }

        // Procedural amber/ivory split-flap departure gantry board bridging platform entry (`x = -12.4`).
        for &gz in &[-10.2_f32, 10.2] {
            b.surface_box(
                base + Vec3::new(-12.4, 4.15, gz),
                Vec3::new(0.68, 7.8, 0.68),
                iron,
                Surface::Sheet,
            );
        }
        b.surface_box(
            base + Vec3::new(-12.4, 6.55, 0.0),
            Vec3::new(0.92, 3.75, 20.6),
            flap_board,
            Surface::Concrete,
        );
        b.surface_box(
            base + Vec3::new(-12.4, 8.50, 0.0),
            Vec3::new(1.04, 0.24, 21.0),
            brass,
            Surface::Sheet,
        );
        b.surface_box(
            base + Vec3::new(-12.4, 4.62, 0.0),
            Vec3::new(1.04, 0.22, 21.0),
            brass,
            Surface::Sheet,
        );
        let _ = flap_amber;
        // Real illuminated Split-Flap Regional Rail Departure Timetable on BOTH faces of concourse gantry!
        b.add_sign(DiegeticSign::new(
            base + Vec3::new(-12.92, 6.55, 0.0),
            Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
            19.2,
            3.45,
            SignStyle::IlluminatedCellar,
            [
                "GRAND CENTRAL UNION TERMINAL - REGIONAL DEPARTURES",
                "08:15  CORDILLERA ALPINE EXPRESS   TRACK 1   BOARDING",
                "08:40  LAKEFRONT MARITIME PORT     TRACK 2   ON TIME",
                "09:05  HEARTLAND INTERCITY RAIL    TRACK 3   ON TIME",
                "09:30  AIRPORT SKY-LINK EXPRESS    TRACK 4   ON TIME",
            ],
        ));
        b.add_sign(DiegeticSign::new(
            base + Vec3::new(-11.88, 6.55, 0.0),
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            19.2,
            3.45,
            SignStyle::IlluminatedCellar,
            [
                "PLATFORMS 1-4  |  CONCOURSE & TICKET HALL",
                "DINING MEZZANINE  |  TAXI FORECOURT  |  SUBWAY LINK",
            ],
        ));

        // Elevated timber-and-brass mezzanine café gallery (`y = 3.85 m`) along north/west concourse wall.
        let mez_y = 3.85_f32;
        b.surface_box(
            base + Vec3::new(-27.0, mez_y, -17.6),
            Vec3::new(28.0, 0.36, 9.2),
            oak,
            Surface::Oak,
        );
        for mx in [-39.0_f32, -31.0, -23.0, -15.0] {
            b.surface_box(
                base + Vec3::new(mx, mez_y * 0.5, -13.3),
                Vec3::new(0.46, mez_y, 0.46),
                iron,
                Surface::Sheet,
            );
            b.surface_box(
                base + Vec3::new(mx + 2.8, mez_y + 0.56, -16.8),
                Vec3::new(1.45, 0.82, 1.45),
                walnut,
                Surface::Oak,
            );
            b.surface_box(
                base + Vec3::new(mx + 2.8, mez_y + 0.99, -16.8),
                Vec3::new(1.52, 0.06, 1.52),
                terrazzo_a,
                Surface::Terrazzo,
            );
        }
        b.surface_box(
            base + Vec3::new(-27.0, mez_y + 1.02, -13.1),
            Vec3::new(28.0, 0.12, 0.16),
            brass,
            Surface::Sheet,
        );
        // Espresso bar along mezzanine back wall.
        b.surface_box(
            base + Vec3::new(-27.0, mez_y + 0.62, -20.6),
            Vec3::new(11.0, 0.96, 1.45),
            walnut,
            Surface::Oak,
        );
        b.surface_box(
            base + Vec3::new(-27.0, mez_y + 1.13, -20.6),
            Vec3::new(11.3, 0.10, 1.65),
            terrazzo_a,
            Surface::Terrazzo,
        );

        // Twin inclined escalators (`RUN = 10.0, RISE = 3.85, LEVEL_END = 1.25, PITCH = 0.4`, matching `hotel_escalator.rs`).
        let run = 10.0_f32;
        let rise = mez_y;
        let steps = (run / 0.4) as usize;
        for &ex in &[-32.5_f32, -21.5] {
            for si in 0..steps {
                let frac = (si as f32 + 0.5) / steps as f32;
                let sz = -3.1 - frac * run;
                let sy = 0.28 + frac * (rise - 0.28);
                b.surface_box(
                    base + Vec3::new(ex, sy - 0.16, sz),
                    Vec3::new(1.38, 0.30, 0.42),
                    steel,
                    Surface::Sheet,
                );
            }
            for side in [-0.78_f32, 0.78] {
                let p0 = base + Vec3::new(ex + side, 0.75, -3.1);
                let p1 = base + Vec3::new(ex + side, rise + 0.52, -3.1 - run);
                span_beam(b, p0, p1, 0.14, 0.85, steel);
                span_beam(
                    b,
                    p0 + Vec3::Y * 0.62,
                    p1 + Vec3::Y * 0.62,
                    0.16,
                    0.12,
                    iron,
                );
            }
            b.surface_box(
                base + Vec3::new(ex, 0.30, -2.45),
                Vec3::new(1.66, 0.18, 1.25),
                steel,
                Surface::Sheet,
            );
        }
    };

    // Parabolic arched wrought-iron vault truss helper (`full_skin = true` for exterior, sliced for cutaway).
    let emit_vault = |b: &mut Batch, full_skin: bool| {
        let segs = 12usize;
        let max_seg = if full_skin { segs } else { segs / 2 };
        let arch_x_positions = [-11.5_f32, -1.0, 9.5, 20.0, 30.5, 41.0];
        let arch_pt = |ax: f32, idx: usize| -> Vec3 {
            let u = (idx as f32 / segs as f32) * 2.0 - 1.0; // -1 (north) .. +1 (south)
            let z = u * (half_z - 0.6);
            let y = 7.4 + (plan.pylon_height_m - 7.4) * (1.0 - u * u).max(0.0).sqrt();
            base + Vec3::new(ax, y, z)
        };
        for &ax in &arch_x_positions {
            // North & (when exterior) south vertical springing columns.
            b.surface_box(
                base + Vec3::new(ax, 3.8, -(half_z - 0.6)),
                Vec3::new(0.95, 7.6, 0.95),
                iron,
                Surface::Sheet,
            );
            if full_skin {
                b.surface_box(
                    base + Vec3::new(ax, 3.8, half_z - 0.6),
                    Vec3::new(0.95, 7.6, 0.95),
                    iron,
                    Surface::Sheet,
                );
            }
            for s in 0..max_seg {
                span_beam(b, arch_pt(ax, s), arch_pt(ax, s + 1), 0.72, 0.88, iron);
            }
        }
        // Longitudinal purlins + zinc outer skirt + translucent glass barrel skylight ribbon.
        for s in 0..max_seg {
            let p0 = arch_pt(-11.5, s);
            let p1 = arch_pt(41.0, s);
            let q0 = arch_pt(-11.5, s + 1);
            let q1 = arch_pt(41.0, s + 1);
            span_beam(b, p0, p1, 0.28, 0.28, iron);
            let is_skylight = (3..=8).contains(&s);
            if is_skylight {
                b.surface_face([p0, q0, q1, p1], glass, Surface::DisplayGlass);
                b.surface_face([p1, q1, q0, p0], glass, Surface::DisplayGlass);
            } else {
                let mid = (p0 + p1 + q0 + q1) * 0.25;
                let span_z = (q0 - p0).length();
                let tilt = (q0.y - p0.y).atan2(q0.z - p0.z);
                b.surface_oriented_box(
                    mid,
                    Vec3::new(53.0, 0.24, span_z + 0.14),
                    Quat::from_rotation_x(-tilt),
                    zinc,
                    Surface::Sheet,
                );
            }
        }
    };

    // --- 1. Full Closed Exterior (`--exterior` or standing outdoors) ---
    let ext = &mut bg.exterior.ground;
    emit_concourse_and_trains(ext);
    // Beaux-Arts limestone headhouse (`x = -42..-11.5 m`) with arched south/west colonnade & grand lunette.
    ext.surface_box(
        base + Vec3::new(-26.8, 7.8, -(half_z - 0.8)),
        Vec3::new(31.2, 15.6, 1.6),
        limestone,
        Surface::TowerDressedStone,
    );
    ext.surface_box(
        base + Vec3::new(-41.2, 7.8, 0.0),
        Vec3::new(1.8, 15.6, plan.length_m),
        limestone,
        Surface::TowerDressedStone,
    );
    ext.surface_box(
        base + Vec3::new(-26.8, 15.8, 0.0),
        Vec3::new(32.4, 1.1, plan.length_m + 1.4),
        stone_trim,
        Surface::TowerDressedStone,
    );
    ext.surface_box(
        base + Vec3::new(-26.8, 17.2, 0.0),
        Vec3::new(26.5, 2.2, 34.0),
        zinc,
        Surface::Sheet,
    );
    // Rhythmic limestone piers & tall glazed bays across south facade + projecting bronze canopy.
    for px in [-41.0_f32, -35.4, -29.8, -24.2, -18.6, -12.6] {
        ext.surface_box(
            base + Vec3::new(px, 7.8, half_z - 0.7),
            Vec3::new(1.75, 15.6, 1.75),
            limestone,
            Surface::TowerDressedStone,
        );
    }
    ext.surface_box(
        base + Vec3::new(-26.8, 13.6, half_z - 0.7),
        Vec3::new(31.2, 3.6, 1.6),
        limestone,
        Surface::TowerDressedStone,
    );
    ext.surface_box(
        base + Vec3::new(-26.8, 7.2, half_z - 0.65),
        Vec3::new(28.5, 9.6, 0.35),
        glass,
        Surface::FacadeGlass,
    );
    ext.surface_box(
        base + Vec3::new(-26.8, 4.35, half_z + 2.2),
        Vec3::new(22.0, 0.46, 4.8),
        bronze,
        Surface::Concrete,
    );
    ext.surface_box(
        base + Vec3::new(-26.8, 4.18, half_z + 4.55),
        Vec3::new(22.2, 0.22, 0.24),
        brass,
        Surface::Sheet,
    );
    // Grand Beaux-Arts Exterior Carved Limestone Terminal Crest crowning the South Entrance Marquee!
    ext.add_sign(DiegeticSign::new(
        base + Vec3::new(-26.8, 5.25, half_z + 4.62),
        Quat::IDENTITY,
        14.5,
        1.75,
        SignStyle::CarvedStone,
        [
            "GRAND CENTRAL UNION TERMINAL - EST. 1913",
            "REGIONAL RAIL | ALPINE EXPRESS | HARBOR & AIRPORT LINK",
        ],
    ));
    // Gilded circular-framed clock medallion crowning the south entrance cornice.
    ext.surface_box(
        base + Vec3::new(-26.8, 16.4, half_z + 0.55),
        Vec3::new(4.4, 4.4, 0.9),
        brass,
        Surface::Sheet,
    );
    ext.surface_box(
        base + Vec3::new(-26.8, 16.4, half_z + 0.98),
        Vec3::new(3.4, 3.4, 0.28),
        flap_ivory,
        Surface::UpperLimewash,
    );
    ext.surface_box(
        base + Vec3::new(-26.8, 17.05, half_z + 1.15),
        Vec3::new(0.18, 1.25, 0.10),
        iron,
        Surface::Sheet,
    );
    ext.surface_box(
        base + Vec3::new(-26.25, 16.4, half_z + 1.15),
        Vec3::new(1.05, 0.18, 0.10),
        iron,
        Surface::Sheet,
    );
    // South taxi forecourt drive strip & low north side masonry wall along train shed.
    ext.surface_box(
        base + Vec3::new(0.0, 0.06, half_z + 4.6),
        Vec3::new(plan.width_m + 4.0, 0.08, 5.2),
        asphalt,
        Surface::Asphalt,
    );
    ext.surface_box(
        base + Vec3::new(15.0, 3.8, -(half_z - 0.6)),
        Vec3::new(52.5, 7.4, 0.9),
        limestone,
        Surface::TowerDressedStone,
    );
    ext.surface_box(
        base + Vec3::new(15.0, 3.8, half_z - 0.6),
        Vec3::new(52.5, 7.4, 0.45),
        glass,
        Surface::FacadeGlass,
    );
    emit_vault(ext, true);

    // --- 2. Dramatic Interior Cutaway (sliced headhouse & south barrel vault removed) ---
    let cut = &mut bg.cutaway;
    emit_concourse_and_trains(cut);
    cut.surface_box(
        base + Vec3::new(-26.8, 5.4, -(half_z - 0.8)),
        Vec3::new(31.2, 10.8, 1.4),
        limestone,
        Surface::TowerDressedStone,
    );
    cut.surface_box(
        base + Vec3::new(-41.2, 5.4, 0.0),
        Vec3::new(1.4, 10.8, plan.length_m),
        limestone,
        Surface::TowerDressedStone,
    );
    cut.surface_box(
        base + Vec3::new(15.0, 4.1, -(half_z - 0.6)),
        Vec3::new(52.5, 8.2, 0.9),
        limestone,
        Surface::TowerDressedStone,
    );
    cut.surface_box(
        base + Vec3::new(-26.8, 10.9, -(half_z - 0.8)),
        Vec3::new(31.4, 0.24, 1.56),
        poche,
        Surface::Concrete,
    );
    cut.surface_box(
        base + Vec3::new(-41.2, 10.9, 0.0),
        Vec3::new(1.56, 0.24, plan.length_m + 0.2),
        poche,
        Surface::Concrete,
    );
    // Low foreground south poché cutaway curb preserving full footprint read.
    cut.surface_box(
        base + Vec3::new(0.0, 0.42, half_z - 0.45),
        Vec3::new(plan.width_m, 0.72, 0.85),
        limestone,
        Surface::TowerDressedStone,
    );
    cut.surface_box(
        base + Vec3::new(0.0, 0.82, half_z - 0.45),
        Vec3::new(plan.width_m + 0.1, 0.16, 0.96),
        poche,
        Surface::Concrete,
    );
    emit_vault(cut, false);

    bg.interior_lights.extend([
        work_block::office::Light {
            position: base + Vec3::new(-26.0, 9.2, 0.0),
            lumens: 18_000.0,
            range: 36.0,
        },
        work_block::office::Light {
            position: base + Vec3::new(-12.4, 8.2, 0.0),
            lumens: 14_000.0,
            range: 28.0,
        },
        work_block::office::Light {
            position: base + Vec3::new(10.0, 10.5, 0.0),
            lumens: 18_000.0,
            range: 38.0,
        },
        work_block::office::Light {
            position: base + Vec3::new(28.0, 10.5, 0.0),
            lumens: 16_000.0,
            range: 34.0,
        },
    ]);
    bg
}

/// *G-Cans*-inspired Subterranean Flood-Retention "Cathedral Cistern" (`74 × 42 m`, Report 15 §3B):
/// Exterior displays an unassuming public grass park terrace & brutalist concrete intake lantern;
/// interior cutaway reveals 15 monolithic raw-concrete battered rectangular columns rising above a
/// reflective turquoise retention basin, galvanized catwalk balcony & cool-daylight oculus shafts.
fn build_cathedral_cistern(plan: &MegaStructurePlan, anchor: Vec3) -> BuildingGeometry {
    let mut bg = BuildingGeometry::default();
    let y0 = plan.water_level_m;
    let base = anchor + Vec3::Y * y0;
    let half_x = plan.width_m * 0.5; // 37 m
    let half_z = plan.length_m * 0.5; // 21 m

    let conc_raw = color([0.64, 0.65, 0.63], 1.0);
    let conc_light = color([0.74, 0.75, 0.72], 1.0);
    let conc_wet = color([0.39, 0.45, 0.44], 1.0);
    let conc_seam = color([0.46, 0.47, 0.46], 1.0);
    let conc_dark = color([0.28, 0.30, 0.31], 1.0);
    let water_teal = color([0.14, 0.42, 0.47], 0.94);
    let basin_bed = color([0.09, 0.25, 0.30], 1.0);
    let turf = color([0.42, 0.54, 0.30], 1.0);
    let turf_hi = color([0.48, 0.59, 0.33], 1.0);
    let walk = color([0.78, 0.77, 0.72], 1.0);
    let steel = color([0.60, 0.64, 0.68], 1.0);
    let iron = color([0.20, 0.22, 0.25], 1.0);
    let wood = color([0.62, 0.44, 0.26], 1.0);
    let glass = color([0.66, 0.84, 0.90], 1.0);
    let sodium = color([1.0, 0.82, 0.46], 1.0);
    let shaft_glow = color([0.74, 0.89, 0.96], 0.32);
    let poche = color([0.11, 0.12, 0.14], 1.0);
    let leaf = color([0.23, 0.42, 0.22], 1.0);

    // --- 1. Unassuming manicured public grass park deck + concrete intake pavilion (`--exterior`) ---
    let ext = &mut bg.exterior.ground;
    ext.surface_box(
        base + Vec3::new(0.0, 0.75, 0.0),
        Vec3::new(plan.width_m + 3.0, 1.5, plan.length_m + 3.0),
        conc_raw,
        Surface::Concrete,
    );
    ext.surface_box(
        base + Vec3::new(0.0, 1.56, 0.0),
        Vec3::new(plan.width_m, 0.24, plan.length_m),
        turf,
        Surface::Grass,
    );
    for ix in [-22.0_f32, 0.0, 22.0] {
        ext.surface_box(
            base + Vec3::new(ix, 1.69, 0.0),
            Vec3::new(14.5, 0.04, 28.0),
            turf_hi,
            Surface::Grass,
        );
    }
    // Cross-axial pedestrian park promenades & grand south terrace access steps.
    ext.surface_box(
        base + Vec3::new(0.0, 1.71, 0.0),
        Vec3::new(plan.width_m, 0.06, 4.4),
        walk,
        Surface::Terrazzo,
    );
    ext.surface_box(
        base + Vec3::new(0.0, 1.71, 0.0),
        Vec3::new(4.4, 0.06, plan.length_m),
        walk,
        Surface::Terrazzo,
    );
    for step in 0..5usize {
        let sy = 0.22 + step as f32 * 0.30;
        let sz = half_z + 3.6 - step as f32 * 0.65;
        ext.surface_box(
            base + Vec3::new(0.0, sy, sz),
            Vec3::new(10.5, 0.28, 0.72),
            walk,
            Surface::Terrazzo,
        );
    }
    // Low sculptural concrete park bench perimeter & benches.
    for &(bx, bz) in &[
        (-10.0_f32, 3.4_f32),
        (10.0, 3.4),
        (-10.0, -3.4),
        (10.0, -3.4),
    ] {
        ext.surface_box(
            base + Vec3::new(bx, 2.12, bz),
            Vec3::new(3.4, 0.34, 0.85),
            wood,
            Surface::Oak,
        );
    }
    // Modest brutalist intake control pavilion + louvered flood-ventilation tower.
    ext.surface_box(
        base + Vec3::new(-18.5, 4.2, -9.5),
        Vec3::new(15.5, 5.2, 10.5),
        conc_light,
        Surface::Concrete,
    );
    ext.surface_box(
        base + Vec3::new(-18.5, 6.95, -9.5),
        Vec3::new(16.4, 0.55, 11.4),
        conc_dark,
        Surface::Concrete,
    );
    ext.surface_box(
        base + Vec3::new(-18.5, 3.65, -4.15),
        Vec3::new(6.8, 3.4, 0.28),
        glass,
        Surface::FacadeGlass,
    );
    ext.surface_box(
        base + Vec3::new(-23.2, 7.6, -11.4),
        Vec3::new(5.4, 11.8, 5.4),
        conc_raw,
        Surface::Concrete,
    );
    for ly in [8.4_f32, 9.6, 10.8, 12.0] {
        ext.surface_box(
            base + Vec3::new(-23.2, ly, -11.4),
            Vec3::new(5.65, 0.42, 5.65),
            iron,
            Surface::Sheet,
        );
    }
    // 4 subtle glazed ground skylight lanterns aligned over the hidden subterranean bays below.
    for &lx in &[-10.0_f32, 4.0, 18.0, 30.0] {
        ext.surface_box(
            base + Vec3::new(lx, 2.25, 10.5),
            Vec3::new(5.2, 1.1, 4.2),
            conc_dark,
            Surface::Concrete,
        );
        ext.surface_box(
            base + Vec3::new(lx, 2.86, 10.5),
            Vec3::new(4.6, 0.28, 3.6),
            glass,
            Surface::FacadeGlass,
        );
    }
    // Layered multi-tier tapered park shade trees set inside pale stone planter curbs.
    let leaf_hi = color([0.30, 0.51, 0.26], 1.0);
    let leaf_lo = color([0.18, 0.35, 0.19], 1.0);
    for (ti, &(tx, tz)) in [
        (-29.0_f32, 11.5_f32),
        (-29.0, 4.5),
        (14.5, -11.5),
        (27.5, -11.5),
        (29.0, 3.8),
    ]
    .iter()
    .enumerate()
    {
        let h_var = if ti.is_multiple_of(2) { 1.0 } else { 0.88 };
        ext.surface_box(
            base + Vec3::new(tx, 1.82, tz),
            Vec3::new(2.2, 0.24, 2.2),
            walk,
            Surface::Terrazzo,
        );
        ext.tapered(
            base + Vec3::new(tx, 1.92, tz),
            Vec3::new(0.48, 3.1 * h_var, 0.48),
            0.62,
            wood,
        );
        ext.tapered(
            base + Vec3::new(tx, 4.05 * h_var, tz),
            Vec3::new(4.3, 1.85 * h_var, 4.3),
            0.72,
            leaf_lo,
        );
        ext.tapered(
            base + Vec3::new(tx + 0.28, 5.45 * h_var, tz - 0.22),
            Vec3::new(3.45, 1.65 * h_var, 3.45),
            0.58,
            leaf,
        );
        ext.tapered(
            base + Vec3::new(tx - 0.18, 6.65 * h_var, tz + 0.14),
            Vec3::new(2.25, 1.25 * h_var, 2.25),
            0.32,
            leaf_hi,
        );
    }

    // --- 2. Monumental Subterranean *G-Cans* Column Hall Cutaway ---
    let cut = &mut bg.cutaway;
    let hall_h = plan.pylon_height_m; // 14.8 m
    // Deep earth-section slab base & reflective turquoise flood-retention basin floor.
    cut.surface_box(
        base + Vec3::new(0.0, 0.08, 0.0),
        Vec3::new(plan.width_m + 3.6, 0.16, plan.length_m + 3.6),
        conc_dark,
        Surface::Concrete,
    );
    cut.surface_face(
        [
            base + Vec3::new(-half_x + 1.0, 0.28, -half_z + 1.0),
            base + Vec3::new(-half_x + 1.0, 0.28, half_z - 1.0),
            base + Vec3::new(half_x - 1.0, 0.28, half_z - 1.0),
            base + Vec3::new(half_x - 1.0, 0.28, -half_z + 1.0),
        ],
        water_teal,
        Surface::Water,
    );
    // Deep submerged turquoise basin floor backing the rippled water surface cleanly.
    cut.surface_box(
        base + Vec3::new(0.0, 0.19, 0.0),
        Vec3::new(plan.width_m - 2.0, 0.06, plan.length_m - 2.0),
        basin_bed,
        Surface::Concrete,
    );
    // Thick monolithic north & west subterranean diaphragm walls with earth-cut poché rim + wet band.
    cut.surface_box(
        base + Vec3::new(0.0, hall_h * 0.5, -(half_z - 0.9)),
        Vec3::new(plan.width_m, hall_h, 1.8),
        conc_raw,
        Surface::Concrete,
    );
    cut.surface_box(
        base + Vec3::new(0.0, 1.15, -(half_z - 1.82)),
        Vec3::new(plan.width_m - 2.0, 1.9, 0.14),
        conc_wet,
        Surface::Concrete,
    );
    cut.surface_box(
        base + Vec3::new(-(half_x - 0.9), hall_h * 0.5, 0.0),
        Vec3::new(1.8, hall_h, plan.length_m),
        conc_raw,
        Surface::Concrete,
    );
    cut.surface_box(
        base + Vec3::new(-(half_x - 1.82), 1.15, 0.0),
        Vec3::new(0.14, 1.9, plan.length_m - 2.0),
        conc_wet,
        Surface::Concrete,
    );
    // Top partial park-turf strip perched right above the dark earth-cut section collar for underground read!
    cut.surface_box(
        base + Vec3::new(0.0, hall_h + 0.45, -(half_z - 0.9)),
        Vec3::new(plan.width_m + 0.8, 0.9, 2.4),
        poche,
        Surface::Concrete,
    );
    cut.surface_box(
        base + Vec3::new(0.0, hall_h + 1.02, -(half_z - 0.9)),
        Vec3::new(plan.width_m + 0.8, 0.28, 2.2),
        turf,
        Surface::Grass,
    );
    cut.surface_box(
        base + Vec3::new(-(half_x - 0.9), hall_h + 0.45, 0.0),
        Vec3::new(2.4, 0.9, plan.length_m + 0.8),
        poche,
        Surface::Concrete,
    );
    cut.surface_box(
        base + Vec3::new(-(half_x - 0.9), hall_h + 1.02, 0.0),
        Vec3::new(2.2, 0.28, plan.length_m + 0.8),
        turf,
        Surface::Grass,
    );
    // Massive north bulkhead flood intake surge-shaft sluice portal (`x = 0`).
    cut.surface_box(
        base + Vec3::new(0.0, 5.4, -(half_z - 2.15)),
        Vec3::new(10.8, 10.4, 1.1),
        conc_dark,
        Surface::Concrete,
    );
    cut.surface_box(
        base + Vec3::new(0.0, 5.1, -(half_z - 2.55)),
        Vec3::new(8.2, 9.2, 0.55),
        poche,
        Surface::Concrete,
    );
    for gx in [-2.6_f32, 0.0, 2.6] {
        cut.surface_box(
            base + Vec3::new(gx, 5.1, -(half_z - 2.88)),
            Vec3::new(0.32, 9.0, 0.26),
            iron,
            Surface::Sheet,
        );
    }
    // Foreground south & east sliced basin retention curb collar.
    cut.surface_box(
        base + Vec3::new(0.0, 0.68, half_z - 0.65),
        Vec3::new(plan.width_m, 1.25, 1.3),
        conc_raw,
        Surface::Concrete,
    );
    cut.surface_box(
        base + Vec3::new(half_x - 0.65, 0.68, 0.0),
        Vec3::new(1.3, 1.25, plan.length_m),
        conc_raw,
        Surface::Concrete,
    );
    cut.surface_box(
        base + Vec3::new(0.0, 1.38, half_z - 0.65),
        Vec3::new(plan.width_m + 0.2, 0.22, 1.48),
        poche,
        Surface::Concrete,
    );
    cut.surface_box(
        base + Vec3::new(half_x - 0.65, 1.38, 0.0),
        Vec3::new(1.48, 0.22, plan.length_m + 0.2),
        poche,
        Surface::Concrete,
    );

    // 5 × 3 = 15 towering monolithic battered raw-concrete rectangular pillars (`2.6 × 5.2 m`).
    for (ci, &px) in [-24.0_f32, -12.0, 0.0, 12.0, 24.0].iter().enumerate() {
        for (ri, &pz) in [-11.5_f32, 0.0, 11.5].iter().enumerate() {
            // Gently step down only the nearest south-row section cuts so inner cathedral perspectives stay dramatic.
            let ph = if ri == 2 { hall_h * 0.44 } else { hall_h };
            cut.surface_box(
                base + Vec3::new(px, 0.72, pz),
                Vec3::new(3.25, 1.25, 5.85),
                conc_wet,
                Surface::Concrete,
            );
            cut.surface_box(
                base + Vec3::new(px, 1.55, pz),
                Vec3::new(2.72, 0.85, 5.32),
                conc_wet,
                Surface::Concrete,
            );
            cut.surface_box(
                base + Vec3::new(px, ph * 0.5, pz),
                Vec3::new(2.60, ph, 5.20),
                conc_light,
                Surface::Concrete,
            );
            // Horizontal poured-concrete formwork tie-seam rings every 3.0 m.
            let mut sy = 3.2_f32;
            while sy < ph - 0.8 {
                cut.surface_box(
                    base + Vec3::new(px, sy, pz),
                    Vec3::new(2.68, 0.11, 5.28),
                    conc_seam,
                    Surface::Concrete,
                );
                sy += 3.0;
            }
            if ri < 2 {
                // Monumental flared upper haunch capital.
                cut.surface_box(
                    base + Vec3::new(px, ph - 0.72, pz),
                    Vec3::new(3.85, 1.45, 6.45),
                    conc_raw,
                    Surface::Concrete,
                );
                // Warm amber-sodium industrial floodlight sconce mounted at y = 9.2 m.
                if (ci + ri).is_multiple_of(2) {
                    cut.surface_box(
                        base + Vec3::new(px + 1.38, 9.2, pz),
                        Vec3::new(0.28, 0.48, 1.25),
                        sodium,
                        Surface::Concrete,
                    );
                }
            } else {
                cut.surface_box(
                    base + Vec3::new(px, ph + 0.12, pz),
                    Vec3::new(2.74, 0.24, 5.34),
                    poche,
                    Surface::Concrete,
                );
            }
        }
    }
    // Deep coffered overhead ceiling girder beams running only along the far north-west bay.
    for &px in &[-24.0_f32, -12.0, 0.0, 12.0, 24.0] {
        cut.surface_box(
            base + Vec3::new(px, hall_h - 0.35, -14.5),
            Vec3::new(1.65, 1.65, 11.2),
            conc_dark,
            Surface::Concrete,
        );
    }
    cut.surface_box(
        base + Vec3::new(0.0, hall_h - 0.35, -11.5),
        Vec3::new(plan.width_m - 2.4, 1.65, 1.95),
        conc_dark,
        Surface::Concrete,
    );

    // Dry west entry concrete maintenance apron + suspended galvanized steel inspection catwalk (`y = 7.2 m`).
    cut.surface_box(
        base + Vec3::new(-31.8, 0.56, 0.0),
        Vec3::new(6.8, 0.92, plan.length_m - 4.0),
        conc_raw,
        Surface::Concrete,
    );
    let cw_y = 7.2_f32;
    cut.surface_box(
        base + Vec3::new(-6.0, cw_y, -15.8),
        Vec3::new(56.0, 0.28, 2.35),
        steel,
        Surface::Sheet,
    );
    cut.surface_box(
        base + Vec3::new(-6.0, cw_y + 1.02, -14.68),
        Vec3::new(56.0, 0.08, 0.08),
        steel,
        Surface::Sheet,
    );
    cut.surface_box(
        base + Vec3::new(-6.0, cw_y + 0.54, -14.68),
        Vec3::new(56.0, 0.06, 0.06),
        steel,
        Surface::Sheet,
    );
    // Steel access stair climbing from west maintenance apron up to the inspection catwalk.
    let s0 = base + Vec3::new(-31.2, 1.05, -2.5);
    let s1 = base + Vec3::new(-31.2, cw_y + 0.1, -14.6);
    span_beam(cut, s0, s1, 1.75, 0.32, steel);
    for side in [-0.88_f32, 0.88] {
        span_beam(
            cut,
            s0 + Vec3::new(side, 0.95, 0.0),
            s1 + Vec3::new(side, 0.95, 0.0),
            0.08,
            0.08,
            iron,
        );
    }
    // Tall angled translucent cool-daylight skylight ribbon panes cutting across the cavernous aisle.
    for &bx in &[-18.0_f32, 6.0, 18.0] {
        let p0 = base + Vec3::new(bx - 4.2, hall_h + 0.4, -7.2);
        let p1 = base + Vec3::new(bx - 1.6, hall_h + 0.4, -7.2);
        let p2 = base + Vec3::new(bx + 3.8, 0.35, 3.0);
        let p3 = base + Vec3::new(bx + 1.2, 0.35, 3.0);
        cut.surface_face([p0, p1, p2, p3], shaft_glow, Surface::DisplayGlass);
        cut.surface_face([p3, p2, p1, p0], shaft_glow, Surface::DisplayGlass);
    }

    bg.interior_lights.extend([
        work_block::office::Light {
            position: base + Vec3::new(-18.0, 10.5, -5.0),
            lumens: 20_000.0,
            range: 38.0,
        },
        work_block::office::Light {
            position: base + Vec3::new(0.0, 10.5, 0.0),
            lumens: 22_000.0,
            range: 40.0,
        },
        work_block::office::Light {
            position: base + Vec3::new(18.0, 10.5, -4.0),
            lumens: 20_000.0,
            range: 38.0,
        },
    ]);
    bg
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::{MegaPortal, MegaPortalKind, MegaProjectState, OrientedBox};

    fn test_cable_crossing() -> MegaStructurePlan {
        let anchor = Point::new(200, 300);
        let yaw_rad = 0.6_f64;
        let length_m = 140.0_f32;
        let half_l = f64::from(length_m) * 0.5;
        let sin_y = yaw_rad.sin();
        let cos_y = yaw_rad.cos();
        MegaStructurePlan {
            id: 42,
            kind: MegaKind::CableStayedCrossing,
            state: MegaProjectState::Operational,
            anchor,
            yaw_rad,
            length_m,
            main_span_m: 80.0,
            width_m: 16.4,
            pylon_height_m: 44.0,
            deck_clearance_m: 16.5,
            water_level_m: 4.0,
            crossing_river_width_m: 50,
            owner_chunk: anchor.chunk(),
            bounds: OrientedBox {
                center: [f64::from(anchor.x), f64::from(anchor.y)],
                half_extents: [11.2, half_l],
                angle_rad: -yaw_rad,
            },
            covered_chunks: vec![anchor.chunk()],
            portals: [
                MegaPortal {
                    point: Point::new(
                        (f64::from(anchor.x) - sin_y * half_l).round() as i32,
                        (f64::from(anchor.y) - cos_y * half_l).round() as i32,
                    ),
                    yaw_rad,
                    kind: MegaPortalKind::RoadDeck,
                },
                MegaPortal {
                    point: Point::new(
                        (f64::from(anchor.x) + sin_y * half_l).round() as i32,
                        (f64::from(anchor.y) + cos_y * half_l).round() as i32,
                    ),
                    yaw_rad: yaw_rad + std::f64::consts::PI,
                    kind: MegaPortalKind::RoadDeck,
                },
            ],
            connector_legs: Vec::new(),
        }
    }

    #[test]
    fn cable_crossing_projects_uvs_onto_piers_abutments_and_pylons_and_samples_deck_height() {
        let plan = test_cable_crossing();
        let mut geom = ChunkGeometry::default();
        emit_cable_crossing_detail(&mut geom, &plan, Vec3::ZERO);

        assert!(
            !geom.foundation.surface_projections.is_empty(),
            "bridge piers, abutments, and pylon faces must carry explicit SurfaceProjection UV bases"
        );
        let stone_quads = geom
            .foundation
            .surface_quads
            .iter()
            .filter(|&&(_, s)| s == Surface::TowerDressedStone)
            .count();
        let concrete_quads = geom
            .foundation
            .surface_quads
            .iter()
            .filter(|&&(_, s)| s == Surface::Concrete)
            .count();
        assert!(
            stone_quads >= 36,
            "expected projected dressed-stone pier/abutment faces, got {stone_quads}"
        );
        assert!(
            concrete_quads >= 100,
            "expected projected concrete pylon/deck faces, got {concrete_quads}"
        );

        // Mid-span deck rises to full `water_level_m + deck_clearance_m + 0.03`.
        let mid_y = cable_stayed_crossing_surface_y(
            &plan,
            f64::from(plan.anchor.x),
            f64::from(plan.anchor.y),
            2.0,
        )
        .expect("mid-span deck height");
        assert!(
            (mid_y - (plan.water_level_m + plan.deck_clearance_m + 0.03)).abs() < 0.05,
            "expected mid-span deck near {}, got {mid_y}",
            plan.water_level_m + plan.deck_clearance_m + 0.03
        );

        // Portal entry sits flush above the abutment deck (`water_level_m + 0.55 + 0.03..0.10`),
        // NOT raw terrain below!
        let p0 = plan.portals[0].point;
        let portal_y =
            cable_stayed_crossing_surface_y(&plan, f64::from(p0.x), f64::from(p0.y), 2.0)
                .expect("portal deck height");
        assert!(
            portal_y >= plan.water_level_m + 0.55,
            "portal surface ({portal_y}) must stay above abutment deck {}",
            plan.water_level_m + 0.55
        );

        // Far outside the bridge span returns `None`.
        assert!(
            cable_stayed_crossing_surface_y(
                &plan,
                f64::from(plan.anchor.x) + 200.0,
                f64::from(plan.anchor.y) + 200.0,
                2.0,
            )
            .is_none()
        );
    }

    #[test]
    fn cable_crossing_open_viewpoint_clears_all_pylon_and_abutment_aabbs_and_aims_along_span() {
        let plan = test_cable_crossing();
        let view = cable_stayed_crossing_open_viewpoint(&plan)
            .expect("cable-stayed crossing must yield an open promenade viewpoint");

        assert!(
            plan.covers_bridge_deck(view.spawn_tile),
            "bridge spawn tile {:?} must lie on the walkable covered bridge deck",
            view.spawn_tile
        );

        // Sanity: solid pylon spire and A-frame leg at `-tower_s` MUST report solid intersection.
        let near_ps = -plan.main_span_m * 0.5;
        let near_deck_y = camber_deck_y(&plan, near_ps);
        let pylon_leg_world = cable_stayed_crossing_local_to_world(
            &plan,
            Vec3::new(plan.width_m * 0.5 + 1.0, near_deck_y + 1.5, near_ps),
        );
        assert!(
            cable_stayed_crossing_point_hits_solid(
                &plan,
                pylon_leg_world[0],
                pylon_leg_world[1] as f32,
                pylon_leg_world[2],
                0.0,
            ),
            "solid A-frame concrete pylon leg must register as a solid obstacle"
        );

        // Neither the standing observer nor the ArchViz camera eye (nor the sightline between
        // them) may intersect any pylon, pier, abutment, or median-barrier AABB.
        for height_off in [0.90_f32, 1.55] {
            assert!(
                !cable_stayed_crossing_point_hits_solid(
                    &plan,
                    view.stand_world[0],
                    view.stand_world[1] as f32 + height_off,
                    view.stand_world[2],
                    0.50,
                ),
                "bridge spawn point at +{height_off} m must clear all pylon/abutment AABBs"
            );
        }
        assert!(
            !cable_stayed_crossing_point_hits_solid(
                &plan,
                view.camera_eye_world[0],
                view.camera_eye_world[1] as f32,
                view.camera_eye_world[2],
                0.50,
            ),
            "ArchViz camera eye {:?} must clear all pylon/abutment AABBs",
            view.camera_eye_world
        );

        // Camera forward vector (`-sin(yaw), -cos(yaw)`) must aim along the span toward mid-span & towers.
        let cam_fwd = Vec2::new(-view.camera_yaw_rad.sin(), -view.camera_yaw_rad.cos());
        let to_anchor = Vec2::new(
            (f64::from(plan.anchor.x) - view.camera_eye_world[0]) as f32,
            (f64::from(plan.anchor.y) - view.camera_eye_world[2]) as f32,
        )
        .normalize_or_zero();
        assert!(
            cam_fwd.dot(to_anchor) > 0.85,
            "initial ArchViz bridge camera must aim along the span toward towers/river (dot={:.3})",
            cam_fwd.dot(to_anchor)
        );
    }
}
