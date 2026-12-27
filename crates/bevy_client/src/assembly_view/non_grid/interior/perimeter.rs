//! Party walls have no windows. Only the active street floor has a door.
use super::*;

pub(super) fn emit(
    batch: &mut Batch,
    frame: Frame,
    b: &NonGridBuilding,
    rooms: &Finish,
    ground: bool,
) {
    let [hw, hd] = b.obb.half_extents.map(|m| m as f32);
    let normal = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];
    let camera = Vec3::new(36., 0., 40.).normalize();
    let (sin, cos) = b.obb.angle_rad.sin_cos();
    let dx = f64::from(b.door_world.x) - b.obb.center[0];
    let dz = f64::from(b.door_world.y) - b.obb.center[1];
    let door_local = [(dx * cos + dz * sin) as f32, (-dx * sin + dz * cos) as f32];
    for (i, n) in normal.into_iter().enumerate() {
        let along_x = i >= 2;
        let h = if rooms.archviz {
            rooms.height
        } else if (frame.rot * n).dot(camera) < 0.12 {
            NON_GRID_ISO_BACK_WALL_H
        } else {
            NON_GRID_ISO_CUTAWAY_WALL_H
        };
        let sign = if i % 2 == 0 { 1. } else { -1. };
        let thickness = NON_GRID_WALL_THICKNESS_M;
        let (extent, half_run, door) = if along_x {
            (hd, hw - thickness, door_local[0])
        } else {
            (hw, hd, door_local[1])
        };
        wall(
            batch,
            Vec3::new(frame.origin.x, 0., frame.origin.z),
            frame.rot,
            along_x,
            sign * (extent - thickness * 0.5),
            -sign,
            -half_run,
            half_run,
            frame.origin.y,
            h,
            thickness,
            rooms.wall.1,
            rooms.wall.0,
            rooms.archviz,
            b.party_sides & (1 << i) != 0,
            (ground && b.front_side as usize == i).then_some(door),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn wall(
    batch: &mut Batch,
    center: Vec3,
    rot: Quat,
    along_x: bool,
    perp_coord: f32,
    inward_sign: f32,
    a0: f32,
    a1: f32,
    base_y: f32,
    wall_h: f32,
    wall_t: f32,
    wall_tint: Tint,
    wall_surf: Surface,
    archviz: bool,
    is_party: bool,
    door_along: Option<f32>,
) {
    let span = a1 - a0;
    if span < 0.12 {
        return;
    }
    let oak_trim = color([0.44, 0.30, 0.18], 1.0);
    let door_jamb = color([0.36, 0.24, 0.15], 1.0);
    let poche_cap = color(LINDEN_POCHE_RGB, 1.0);
    let crown_tint = color([0.95, 0.94, 0.90], 1.0);
    let baseboard_h = 0.125_f32;
    let crown_h = 0.085_f32;
    let cap_h = 0.056_f32;

    let emit_box = |batch: &mut Batch,
                    lo: f32,
                    hi: f32,
                    y0: f32,
                    y1: f32,
                    p_off: f32,
                    thick: f32,
                    tint: Tint,
                    surf: Surface| {
        let len = hi - lo;
        let h = y1 - y0;
        if len < 0.03 || h < 0.01 {
            return;
        }
        let mid_a = 0.5 * (lo + hi);
        let mid_y = 0.5 * (y0 + y1);
        let (local_pos, size) = if along_x {
            (
                Vec3::new(mid_a, mid_y, perp_coord + p_off),
                Vec3::new(len, h, thick),
            )
        } else {
            (
                Vec3::new(perp_coord + p_off, mid_y, mid_a),
                Vec3::new(thick, h, len),
            )
        };
        draw_box_projected(batch, center + rot * local_pos, rot, size, tint, surf);
    };

    // Collect ordered openings `(lo, hi, sill_h, head_h)` along `[a0, a1]`.
    let mut openings: Vec<(f32, f32, f32, f32)> = Vec::new();
    let door_half = 0.64_f32;
    if let Some(da) = door_along {
        let min_c = a0 + door_half + 0.18;
        let max_c = a1 - door_half - 0.18;
        if max_c >= min_c {
            let dc = da.clamp(min_c, max_c);
            openings.push((dc - door_half, dc + door_half, 0.0, 2.18_f32.min(wall_h)));
        }
    }
    if archviz && !is_party && wall_h >= 2.10 {
        let sill_h = 0.90_f32;
        let head_h = (wall_h - 0.42).max(1.55);
        let win_half = 0.60_f32;
        let start = a0 + 1.05;
        let end = a1 - 1.05;
        if end > start {
            let count = (((end - start) / 3.2).floor() as usize + 1).clamp(1, 4);
            for i in 0..count {
                let frac = if count == 1 {
                    0.5
                } else {
                    i as f32 / (count - 1) as f32
                };
                let wx = start + (end - start) * frac;
                let wlo = wx - win_half;
                let whi = wx + win_half;
                let clashes_door = openings
                    .iter()
                    .any(|&(olo, ohi, _, _)| whi > olo - 0.45 && wlo < ohi + 0.45);
                if !clashes_door && wlo > a0 + 0.25 && whi < a1 - 0.25 {
                    openings.push((wlo, whi, sill_h, head_h));
                }
            }
        }
    }
    openings.sort_by(|a, b| a.0.total_cmp(&b.0));

    let in_base_off = inward_sign * (wall_t * 0.5 + 0.009);
    let in_crown_off = inward_sign * (wall_t * 0.5 + 0.012);
    let mut cursor = a0;

    for (olo, ohi, sill_h, head_h) in openings {
        if olo > cursor + 0.03 {
            emit_box(
                batch,
                cursor,
                olo,
                base_y,
                base_y + wall_h,
                0.0,
                wall_t,
                wall_tint,
                wall_surf,
            );
            emit_box(
                batch,
                cursor,
                olo,
                base_y,
                base_y + baseboard_h,
                in_base_off,
                0.018,
                oak_trim,
                Surface::Oak,
            );
            if archviz {
                emit_box(
                    batch,
                    cursor,
                    olo,
                    base_y + wall_h - crown_h,
                    base_y + wall_h,
                    in_crown_off,
                    0.024,
                    crown_tint,
                    Surface::UpperLimewash,
                );
            } else {
                emit_box(
                    batch,
                    cursor,
                    olo,
                    base_y + wall_h,
                    base_y + wall_h + cap_h,
                    0.0,
                    wall_t + 0.02,
                    poche_cap,
                    LINDEN_POCHE_SURFACE,
                );
            }
        }

        if sill_h > 0.02 {
            // Daylight window bay: lower apron wall, oak sill/jambs/mullion, upper header.
            emit_box(
                batch,
                olo,
                ohi,
                base_y,
                base_y + sill_h,
                0.0,
                wall_t,
                wall_tint,
                wall_surf,
            );
            emit_box(
                batch,
                olo,
                ohi,
                base_y,
                base_y + baseboard_h,
                in_base_off,
                0.018,
                oak_trim,
                Surface::Oak,
            );
            emit_box(
                batch,
                olo - 0.04,
                ohi + 0.04,
                base_y + sill_h,
                base_y + sill_h + 0.05,
                inward_sign * 0.02,
                wall_t + 0.06,
                oak_trim,
                Surface::Oak,
            );
            emit_box(
                batch,
                olo,
                olo + 0.055,
                base_y + sill_h + 0.05,
                base_y + head_h,
                0.0,
                wall_t + 0.01,
                oak_trim,
                Surface::Oak,
            );
            emit_box(
                batch,
                ohi - 0.055,
                ohi,
                base_y + sill_h + 0.05,
                base_y + head_h,
                0.0,
                wall_t + 0.01,
                oak_trim,
                Surface::Oak,
            );
            let mid = 0.5 * (olo + ohi);
            emit_box(
                batch,
                mid - 0.02,
                mid + 0.02,
                base_y + sill_h + 0.05,
                base_y + head_h,
                0.0,
                0.045,
                oak_trim,
                Surface::Oak,
            );
        } else {
            // Walkable doorway aligned to `b.door_world`: oak threshold & jamb casings.
            emit_box(
                batch,
                olo,
                ohi,
                base_y,
                base_y + 0.018,
                0.0,
                wall_t + 0.04,
                door_jamb,
                Surface::DoorTimber,
            );
            emit_box(
                batch,
                olo,
                olo + 0.075,
                base_y,
                base_y + head_h,
                0.0,
                wall_t + 0.025,
                door_jamb,
                Surface::DoorTimber,
            );
            emit_box(
                batch,
                ohi - 0.075,
                ohi,
                base_y,
                base_y + head_h,
                0.0,
                wall_t + 0.025,
                door_jamb,
                Surface::DoorTimber,
            );
        }

        if archviz && wall_h - head_h > 0.04 {
            emit_box(
                batch,
                olo,
                ohi,
                base_y + head_h,
                base_y + wall_h,
                0.0,
                wall_t,
                wall_tint,
                wall_surf,
            );
            emit_box(
                batch,
                olo - 0.03,
                ohi + 0.03,
                base_y + head_h - 0.04,
                base_y + head_h + 0.02,
                0.0,
                wall_t + 0.03,
                oak_trim,
                Surface::Oak,
            );
            emit_box(
                batch,
                olo,
                ohi,
                base_y + wall_h - crown_h,
                base_y + wall_h,
                in_crown_off,
                0.024,
                crown_tint,
                Surface::UpperLimewash,
            );
        }
        cursor = ohi;
    }

    if a1 > cursor + 0.03 {
        emit_box(
            batch,
            cursor,
            a1,
            base_y,
            base_y + wall_h,
            0.0,
            wall_t,
            wall_tint,
            wall_surf,
        );
        emit_box(
            batch,
            cursor,
            a1,
            base_y,
            base_y + baseboard_h,
            in_base_off,
            0.018,
            oak_trim,
            Surface::Oak,
        );
        if archviz {
            emit_box(
                batch,
                cursor,
                a1,
                base_y + wall_h - crown_h,
                base_y + wall_h,
                in_crown_off,
                0.024,
                crown_tint,
                Surface::UpperLimewash,
            );
        } else {
            emit_box(
                batch,
                cursor,
                a1,
                base_y + wall_h,
                base_y + wall_h + cap_h,
                0.0,
                wall_t + 0.02,
                poche_cap,
                LINDEN_POCHE_SURFACE,
            );
        }
    }
}
