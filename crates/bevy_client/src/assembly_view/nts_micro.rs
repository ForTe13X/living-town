//! *Never Too Small* (NTS) editorial compact interior renderer (Report 15 §4, Phase 2).
//!
//! Renders Type S1 (`RailwayStudio`, 9x6 m, *Tokyo Hinoki & Lime*) and Type S2
//! (`SplitPlinthFlat`, 10x8 m, *Melbourne Terrazzo & Gum*) with monolithic joinery cores,
//! translucent fluted-glass / oak-slat sliding partitions, glowing 2700 K toe-kick & under-cabinet
//! accents, dark section-poché cutaway wall caps, grounded espresso/radio GLBs, and live
//! daytime-vs-sleep transformations driven directly from `Sandbox::world_clock()`.

use super::{
    Batch, FLOOR, FRAC_PI_2, ImportedFixture, Surface, Tint, color, facade::BuildingGeometry,
    ground, r2_props, work_block,
};
use bevy::prelude::*;
use sandbox_world::Sandbox;
use worldgen::{
    ChunkCoord,
    regional::{NtsMicroKind, NtsMicroUnit},
};

fn is_sleep_hour(minute_of_day: u16) -> bool {
    let m = minute_of_day % 1_440;
    !(6 * 60 + 30..21 * 60).contains(&m)
}

struct RoomBuilder<'a> {
    mesh: &'a mut Batch,
    base: Vec3,
}

impl RoomBuilder<'_> {
    /// Place an axis-aligned box where `(x0..x1, y0..y1, z0..z1)` are metres relative to the unit's
    /// north-west interior floor corner `(min.x - 0.5, FLOOR, min.y - 0.5)`.
    fn rect(&mut self, x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32, tint: Tint) {
        let sx = (x1 - x0).abs();
        let sy = (y1 - y0).abs();
        let sz = (z1 - z0).abs();
        if sx < 1e-4 || sy < 1e-4 || sz < 1e-4 {
            return;
        }
        self.mesh.box_at(
            self.base + Vec3::new((x0 + x1) * 0.5, (y0 + y1) * 0.5, (z0 + z1) * 0.5),
            Vec3::new(sx, sy, sz),
            tint,
        );
    }

    fn floor_quad(&mut self, x0: f32, x1: f32, y: f32, z0: f32, z1: f32, tint: Tint, s: Surface) {
        let p0 = self.base + Vec3::new(x0, y, z0);
        let p1 = self.base + Vec3::new(x0, y, z1);
        let p2 = self.base + Vec3::new(x1, y, z1);
        let p3 = self.base + Vec3::new(x1, y, z0);
        self.mesh.surface_face([p0, p1, p2, p3], tint, s);
    }

    fn glass_z(&mut self, x0: f32, x1: f32, y0: f32, y1: f32, z: f32, tint: Tint) {
        let p0 = self.base + Vec3::new(x0, y0, z);
        let p1 = self.base + Vec3::new(x1, y0, z);
        let p2 = self.base + Vec3::new(x1, y1, z);
        let p3 = self.base + Vec3::new(x0, y1, z);
        self.mesh
            .surface_face([p0, p1, p2, p3], tint, Surface::DisplayGlass);
        self.mesh
            .surface_face([p3, p2, p1, p0], tint, Surface::DisplayGlass);
    }

    fn glass_x(&mut self, x: f32, y0: f32, y1: f32, z0: f32, z1: f32, tint: Tint) {
        let p0 = self.base + Vec3::new(x, y0, z0);
        let p1 = self.base + Vec3::new(x, y0, z1);
        let p2 = self.base + Vec3::new(x, y1, z1);
        let p3 = self.base + Vec3::new(x, y1, z0);
        self.mesh
            .surface_face([p0, p1, p2, p3], tint, Surface::DisplayGlass);
        self.mesh
            .surface_face([p3, p2, p1, p0], tint, Surface::DisplayGlass);
    }

    fn indoor_tree(&mut self, x: f32, y0: f32, z: f32, pot_r: f32, h: f32, pot_tint: Tint) {
        let soil = color([0.24, 0.19, 0.14], 1.0);
        let bark = color([0.36, 0.27, 0.19], 1.0);
        let leaf_a = color([0.21, 0.42, 0.24], 1.0);
        let leaf_b = color([0.28, 0.52, 0.29], 1.0);
        let leaf_c = color([0.16, 0.34, 0.19], 1.0);
        let pot_h = pot_r * 1.45;
        self.mesh.tapered(
            self.base + Vec3::new(x, y0, z),
            Vec3::new(pot_r * 2.0, pot_h, pot_r * 2.0),
            1.14,
            pot_tint,
        );
        self.rect(
            x - pot_r * 0.92,
            x + pot_r * 0.92,
            y0 + pot_h - 0.03,
            y0 + pot_h + 0.01,
            z - pot_r * 0.92,
            z + pot_r * 0.92,
            soil,
        );
        // Sculptural forked multi-stem ficus/olive silhouette.
        for (ox, oz, scale) in [(0.0, 0.0, 1.0), (-0.11, 0.08, 0.78), (0.12, -0.06, 0.84)] {
            let top_y = y0 + pot_h + h * scale;
            let a = self.base + Vec3::new(x + ox * 0.25, y0 + pot_h, z + oz * 0.25);
            let b = self.base + Vec3::new(x + ox, top_y, z + oz);
            let d = b - a;
            let rot = Quat::from_rotation_arc(Vec3::Y, d.normalize());
            self.mesh.oriented_box(
                (a + b) * 0.5,
                Vec3::new(0.038, d.length(), 0.038),
                rot,
                bark,
            );
            for (li, &(lx, ly, lz, r, yaw, pitch, col)) in [
                (0.0, 0.06, 0.0, 0.24, 0.2_f32, 0.18_f32, leaf_a),
                (0.14, -0.02, 0.10, 0.19, 1.1, -0.25, leaf_b),
                (-0.13, 0.01, -0.11, 0.20, 2.2, 0.22, leaf_c),
                (0.09, 0.14, -0.10, 0.16, 0.7, -0.32, leaf_b),
                (-0.10, -0.09, 0.12, 0.17, 1.8, 0.28, leaf_a),
            ]
            .iter()
            .enumerate()
            {
                let _ = li;
                let lr = Quat::from_euler(EulerRot::YXZ, yaw + ox * 4.0, pitch, 0.12);
                let sc = r * (0.72 + 0.35 * scale);
                self.mesh.oriented_box(
                    b + Vec3::new(lx * scale, ly * scale, lz * scale),
                    Vec3::new(sc * 1.45, sc * 0.44, sc * 1.12),
                    lr,
                    col,
                );
            }
        }
    }

    fn framed_art_north(&mut self, x0: f32, x1: f32, y0: f32, y1: f32, z: f32, accent: Tint) {
        let frame = color([0.38, 0.28, 0.19], 1.0);
        let mat = color([0.95, 0.94, 0.90], 1.0);
        let tone2 = color([0.22, 0.26, 0.30], 1.0);
        self.rect(x0, x1, y0, y1, z, z + 0.03, frame);
        self.rect(
            x0 + 0.04,
            x1 - 0.04,
            y0 + 0.04,
            y1 - 0.04,
            z + 0.02,
            z + 0.04,
            mat,
        );
        let w = x1 - x0;
        let h = y1 - y0;
        self.rect(
            x0 + w * 0.18,
            x0 + w * 0.68,
            y0 + h * 0.28,
            y0 + h * 0.78,
            z + 0.032,
            z + 0.046,
            accent,
        );
        self.rect(
            x0 + w * 0.48,
            x0 + w * 0.82,
            y0 + h * 0.18,
            y0 + h * 0.52,
            z + 0.036,
            z + 0.050,
            tone2,
        );
    }

    fn brass_pendant(&mut self, x: f32, shade_y: f32, ceil_y: f32, z: f32, radius: f32) {
        let cord = color([0.14, 0.14, 0.15], 1.0);
        let brass = color([0.79, 0.64, 0.34], 1.0);
        let bulb = color([1.0, 0.93, 0.76], 1.0);
        self.rect(
            x - 0.012,
            x + 0.012,
            shade_y + 0.12,
            ceil_y,
            z - 0.012,
            z + 0.012,
            cord,
        );
        self.mesh.tapered(
            self.base + Vec3::new(x, shade_y, z),
            Vec3::new(radius * 2.0, 0.16, radius * 2.0),
            0.38,
            brass,
        );
        self.rect(
            x - radius * 0.48,
            x + radius * 0.48,
            shade_y - 0.04,
            shade_y + 0.02,
            z - radius * 0.48,
            z + radius * 0.48,
            bulb,
        );
    }

    fn fluted_leaf_z(&mut self, x0: f32, x1: f32, y0: f32, y1: f32, z: f32) {
        let steel = color([0.16, 0.17, 0.19], 1.0);
        let glass = color([0.78, 0.85, 0.87], 1.0);
        let rib = color([0.62, 0.68, 0.71], 1.0);
        self.rect(x0, x1, y0, y0 + 0.045, z - 0.024, z + 0.024, steel);
        self.rect(x0, x1, y1 - 0.045, y1, z - 0.024, z + 0.024, steel);
        self.rect(x0, x0 + 0.04, y0, y1, z - 0.024, z + 0.024, steel);
        self.rect(x1 - 0.04, x1, y0, y1, z - 0.024, z + 0.024, steel);
        self.glass_z(x0 + 0.04, x1 - 0.04, y0 + 0.045, y1 - 0.045, z, glass);
        let mut rx = x0 + 0.16;
        while rx < x1 - 0.08 {
            self.rect(
                rx,
                rx + 0.014,
                y0 + 0.05,
                y1 - 0.05,
                z - 0.008,
                z + 0.008,
                rib,
            );
            rx += 0.11;
        }
    }

    fn fluted_leaf_x(&mut self, x: f32, y0: f32, y1: f32, z0: f32, z1: f32) {
        let steel = color([0.16, 0.17, 0.19], 1.0);
        let glass = color([0.78, 0.85, 0.87], 1.0);
        let rib = color([0.62, 0.68, 0.71], 1.0);
        self.rect(x - 0.024, x + 0.024, y0, y0 + 0.045, z0, z1, steel);
        self.rect(x - 0.024, x + 0.024, y1 - 0.045, y1, z0, z1, steel);
        self.rect(x - 0.024, x + 0.024, y0, y1, z0, z0 + 0.04, steel);
        self.rect(x - 0.024, x + 0.024, y0, y1, z1 - 0.04, z1, steel);
        self.glass_x(x, y0 + 0.045, y1 - 0.045, z0 + 0.04, z1 - 0.04, glass);
        let mut rz = z0 + 0.16;
        while rz < z1 - 0.08 {
            self.rect(
                x - 0.008,
                x + 0.008,
                y0 + 0.05,
                y1 - 0.05,
                rz,
                rz + 0.014,
                rib,
            );
            rz += 0.11;
        }
    }
}

/// Draw crisp full-height North & West back walls and low foreground South & East cutaway curbs,
/// all capped with dark architectural section-poché graphite rims + exterior surround plinth.
fn draw_shell(
    rb: &mut RoomBuilder<'_>,
    w: f32,
    d: f32,
    wall_h: f32,
    wall_tint: Tint,
    ext_tint: Tint,
    door_x0: f32,
    door_x1: f32,
) {
    let wt = 0.24_f32;
    let curb_h = 0.40_f32;
    let poche = color([0.14, 0.15, 0.17], 1.0);
    let plinth = color([0.46, 0.45, 0.42], 1.0);
    let frame = color([0.16, 0.17, 0.19], 1.0);
    let sill = color([0.74, 0.59, 0.42], 1.0);
    let sky_glass = color([0.66, 0.80, 0.89], 1.0);
    let deck_wood = color([0.58, 0.46, 0.34], 1.0);

    // Ground slab foundation + crisp warm timber stoop outside south entry threshold.
    rb.rect(-0.20, w + 0.20, -FLOOR - 0.06, 0.0, -0.20, d + 0.20, plinth);
    rb.rect(
        door_x0 - 0.35,
        door_x1 + 0.35,
        -FLOOR + 0.02,
        -0.02,
        d,
        d + 1.05,
        deck_wood,
    );

    // North tall back wall (with wide clerestory/garden picture window on upper east bay).
    rb.rect(0.0, w, 0.0, wall_h, -0.04, 0.04, ext_tint);
    rb.rect(0.0, w, 0.0, wall_h, 0.04, wt, wall_tint);
    rb.rect(
        -0.04,
        w + 0.04,
        wall_h,
        wall_h + 0.075,
        -0.05,
        wt + 0.01,
        poche,
    );

    // West tall back wall.
    rb.rect(-0.04, 0.04, 0.0, wall_h, 0.0, d, ext_tint);
    rb.rect(0.04, wt, 0.0, wall_h, 0.0, d, wall_tint);
    rb.rect(
        -0.05,
        wt + 0.01,
        wall_h,
        wall_h + 0.075,
        -0.04,
        d + 0.04,
        poche,
    );

    // Architectural picture window inset on upper west wall (daylight key focal frame).
    let wz0 = d * 0.54;
    let wz1 = (d - 0.75).max(wz0 + 1.2);
    rb.rect(wt - 0.06, wt + 0.03, 0.82, 2.55, wz0, wz1, frame);
    rb.rect(
        wt - 0.03,
        wt + 0.04,
        0.88,
        2.49,
        wz0 + 0.06,
        wz1 - 0.06,
        sky_glass,
    );
    let wmid = (wz0 + wz1) * 0.5;
    rb.rect(
        wt - 0.01,
        wt + 0.05,
        0.86,
        2.51,
        wmid - 0.025,
        wmid + 0.025,
        frame,
    );
    rb.rect(
        wt - 0.02,
        wt + 0.14,
        0.78,
        0.84,
        wz0 - 0.04,
        wz1 + 0.04,
        sill,
    );

    // South foreground low cutaway curb (split cleanly around entry doorway).
    rb.rect(0.0, door_x0, 0.0, curb_h, d - wt, d, wall_tint);
    rb.rect(
        0.0,
        door_x0,
        curb_h,
        curb_h + 0.065,
        d - wt - 0.01,
        d + 0.01,
        poche,
    );
    rb.rect(door_x1, w, 0.0, curb_h, d - wt, d, wall_tint);
    rb.rect(
        door_x1,
        w,
        curb_h,
        curb_h + 0.065,
        d - wt - 0.01,
        d + 0.01,
        poche,
    );
    // Warm timber door threshold strip & open inward slim oak door leaf.
    rb.rect(door_x0, door_x1, 0.0, 0.04, d - wt, d, sill);
    rb.rect(
        door_x0,
        door_x0 + 0.06,
        0.0,
        curb_h + 0.06,
        d - wt,
        d,
        frame,
    );
    rb.rect(
        door_x1 - 0.06,
        door_x1,
        0.0,
        curb_h + 0.06,
        d - wt,
        d,
        frame,
    );

    // East foreground low cutaway curb.
    rb.rect(w - wt, w, 0.0, curb_h, 0.0, d, wall_tint);
    rb.rect(
        w - wt - 0.01,
        w + 0.01,
        curb_h,
        curb_h + 0.065,
        -0.04,
        d + 0.04,
        poche,
    );
}

/// Assemble a complete standalone [`BuildingGeometry`] for a *Never Too Small* compact unit.
pub(super) fn build_unit_geometry(
    world: &Sandbox,
    unit: &NtsMicroUnit,
    coord: ChunkCoord,
) -> BuildingGeometry {
    let mut output = BuildingGeometry::default();
    if unit.id.chunk() != coord {
        return output;
    }
    let sleep = is_sleep_hour(world.world_clock().minute_of_day);
    let origin = ground(coord.origin());
    let base = ground(unit.min) - origin + Vec3::new(-0.5, FLOOR, -0.5);
    let (wi, di) = unit.kind.footprint_m();
    let w = wi as f32;
    let d = di as f32;
    let light_gain = if sleep { 1.45_f32 } else { 0.85_f32 };

    match unit.kind {
        NtsMicroKind::RailwayStudio => {
            let mut rb = RoomBuilder {
                mesh: &mut output.cutaway,
                base,
            };
            let wall_lime = color([0.92, 0.90, 0.85], 1.0);
            let ext_cedar = color([0.28, 0.25, 0.23], 1.0);
            let hinoki = color([0.80, 0.67, 0.49], 1.0);
            let hinoki_dark = color([0.65, 0.52, 0.36], 1.0);
            let seam = color([0.26, 0.21, 0.16], 1.0);
            let zellige = color([0.75, 0.81, 0.76], 1.0);
            let walnut = color([0.44, 0.31, 0.20], 1.0);
            let led_warm = color([1.0, 0.89, 0.65], 1.0);
            let porcelain = color([0.95, 0.95, 0.93], 1.0);
            let brass = color([0.81, 0.66, 0.35], 1.0);
            let steel = color([0.16, 0.17, 0.19], 1.0);
            let terracotta = color([0.72, 0.36, 0.24], 1.0);
            let sage = color([0.46, 0.57, 0.47], 1.0);
            let rug_oat = color([0.85, 0.81, 0.73], 1.0);
            let linen = color([0.94, 0.92, 0.88], 1.0);

            draw_shell(&mut rb, w, d, 3.05, wall_lime, ext_cedar, 0.92, 1.98);
            // Continuous pale soap-washed planked floor.
            rb.floor_quad(
                0.22,
                w - 0.22,
                0.015,
                0.22,
                d - 0.22,
                color([0.85, 0.78, 0.66], 1.0),
                Surface::UpperBoards,
            );

            // Monolithic North "Living Box" joinery core (wet room + recessed galley + wardrobe).
            let core_z = 1.48;
            let core_h = 2.68;
            rb.rect(0.24, w - 0.24, 0.0, 0.08, 0.24, core_z - 0.08, seam);
            // West bay: translucent fluted-glass wet room.
            rb.floor_quad(
                0.26,
                2.55,
                0.032,
                0.26,
                core_z,
                color([0.78, 0.77, 0.73], 1.0),
                Surface::ApartmentLobbyTerrazzo,
            );
            rb.rect(
                0.26,
                2.55,
                0.03,
                2.42,
                0.24,
                0.32,
                color([0.84, 0.83, 0.79], 1.0),
            );
            rb.rect(2.50, 2.60, 0.0, core_h, 0.24, core_z, hinoki);
            rb.rect(0.24, 2.60, 2.38, core_h, 0.24, core_z, hinoki);
            rb.fluted_leaf_z(0.28, 1.42, 0.04, 2.38, core_z - 0.02);
            rb.fluted_leaf_z(1.42, 2.50, 0.04, 2.38, core_z - 0.08);
            // Toilet, travertine basin vanity, glowing brass mirror halo & shower riser.
            rb.rect(0.54, 0.98, 0.04, 0.42, 0.38, 0.92, porcelain);
            rb.rect(0.52, 1.00, 0.42, 0.86, 0.34, 0.56, porcelain);
            rb.rect(1.30, 2.15, 0.58, 0.84, 0.34, 0.82, hinoki_dark);
            rb.rect(1.46, 1.98, 0.84, 0.96, 0.40, 0.74, porcelain);
            rb.rect(1.44, 2.02, 1.18, 1.88, 0.31, 0.35, led_warm);
            rb.rect(
                1.49,
                1.97,
                1.23,
                1.83,
                0.33,
                0.37,
                color([0.76, 0.82, 0.85], 1.0),
            );
            rb.rect(2.26, 2.31, 0.95, 2.16, 0.38, 0.43, brass);

            // Center bay: recessed galley kitchenette + sage zellige backsplash + 2700 K LED strip.
            let kx0 = 2.60;
            let kx1 = 6.18;
            rb.rect(kx0, kx1, 0.08, 0.86, 0.24, core_z, hinoki);
            for sx in [3.32, 4.04, 4.76, 5.48] {
                rb.rect(
                    sx - 0.01,
                    sx + 0.01,
                    0.09,
                    0.85,
                    core_z - 0.01,
                    core_z + 0.012,
                    seam,
                );
                rb.rect(
                    sx - 0.22,
                    sx - 0.08,
                    0.76,
                    0.79,
                    core_z,
                    core_z + 0.024,
                    brass,
                );
            }
            rb.rect(kx0, kx1, 0.86, 0.92, 0.24, core_z + 0.04, walnut);
            rb.rect(kx0, kx1, 0.92, 1.72, 0.24, 0.34, zellige);
            // Dark recessed sink + arched brass tap + induction hob.
            rb.rect(3.05, 3.78, 0.90, 0.94, 0.52, 1.08, steel);
            rb.rect(3.38, 3.44, 0.94, 1.28, 0.42, 0.48, brass);
            rb.rect(3.38, 3.44, 1.24, 1.29, 0.42, 0.66, brass);
            rb.rect(4.25, 5.02, 0.92, 0.945, 0.54, 1.12, steel);
            // Glowing recessed 2700 K under-cabinet LED bar + upper handleless hinoki cabinetry.
            rb.rect(kx0 + 0.08, kx1 - 0.08, 1.66, 1.72, 0.34, 0.48, led_warm);
            rb.rect(kx0, kx1, 1.72, core_h, 0.24, 0.82, hinoki);
            for sx in [3.50, 4.40, 5.30] {
                rb.rect(sx - 0.01, sx + 0.01, 1.73, core_h - 0.02, 0.81, 0.832, seam);
            }
            // Floating thin ceramic display shelf with stacked stoneware.
            rb.rect(kx0 + 0.24, kx1 - 0.30, 1.32, 1.36, 0.34, 0.60, walnut);
            for (px, col) in [
                (3.15, porcelain),
                (3.42, porcelain),
                (3.76, sage),
                (4.65, terracotta),
                (5.05, porcelain),
            ] {
                rb.rect(px, px + 0.16, 1.36, 1.54, 0.39, 0.55, col);
            }

            // East bay: full-height flush handleless wardrobe + recessed display coat niche.
            let wx0 = 6.18;
            let wx1 = w - 0.26;
            rb.rect(wx0, wx0 + 1.55, 0.08, core_h, 0.24, core_z, hinoki);
            rb.rect(
                wx0 + 0.77,
                wx0 + 0.79,
                0.09,
                core_h - 0.02,
                core_z - 0.01,
                core_z + 0.014,
                seam,
            );
            rb.rect(
                wx0 + 0.68,
                wx0 + 0.71,
                1.05,
                1.48,
                core_z,
                core_z + 0.025,
                brass,
            );
            rb.rect(
                wx0 + 0.85,
                wx0 + 0.88,
                1.05,
                1.48,
                core_z,
                core_z + 0.025,
                brass,
            );
            rb.rect(wx0 + 1.55, wx1, 0.08, 0.42, 0.24, core_z, hinoki_dark);
            rb.rect(wx0 + 1.55, wx1, 0.42, 2.24, 0.24, 0.38, walnut);
            rb.rect(wx0 + 1.55, wx1, 2.24, core_h, 0.24, core_z, hinoki);
            rb.rect(wx0 + 1.62, wx1 - 0.08, 2.18, 2.24, 0.42, 0.60, led_warm);

            // West wall: routine-responsive Murphy wall-bed cabinet + lit twin bookcase niches.
            rb.rect(0.24, 0.82, 0.0, 2.38, 1.68, 2.22, walnut);
            rb.rect(0.24, 0.82, 0.0, 2.38, 3.88, 4.38, walnut);
            for sy in [0.46, 0.92, 1.38, 1.84] {
                rb.rect(0.32, 0.83, sy, sy + 0.035, 1.72, 2.18, hinoki);
                rb.rect(0.32, 0.83, sy + 0.035, sy + 0.26, 1.78, 2.08, terracotta);
                rb.rect(0.32, 0.83, sy, sy + 0.035, 3.92, 4.34, hinoki);
                rb.rect(0.32, 0.83, sy + 0.035, sy + 0.25, 3.98, 4.24, sage);
            }
            rb.rect(0.24, 0.78, 2.14, 2.38, 2.22, 3.88, hinoki);
            // Woven oatmeal area rug grounding the living / sleeping bay.
            rb.rect(1.35, 4.25, 0.016, 0.042, 1.98, 4.28, rug_oat);
            if sleep {
                // Murphy queen platform bed deployed flat for evening sleep mode.
                rb.rect(0.24, 0.46, 0.0, 2.14, 2.22, 3.88, walnut);
                rb.rect(0.46, 0.56, 1.08, 1.15, 2.36, 3.74, led_warm);
                rb.rect(0.48, 2.62, 0.14, 0.34, 2.26, 3.84, hinoki);
                rb.rect(0.54, 2.54, 0.34, 0.54, 2.32, 3.78, linen);
                rb.rect(1.22, 2.56, 0.52, 0.62, 2.30, 3.80, sage);
                rb.rect(2.02, 2.48, 0.60, 0.66, 2.30, 3.80, terracotta);
                rb.rect(0.64, 1.08, 0.54, 0.70, 2.42, 2.98, porcelain);
                rb.rect(0.64, 1.08, 0.54, 0.70, 3.12, 3.68, porcelain);
            } else {
                // Daytime sleek vertical-grain folded oak cabinet + sunlit lounge vignette.
                rb.rect(0.24, 0.74, 0.06, 2.14, 2.22, 3.88, hinoki);
                let mut sz = 2.36;
                while sz < 3.82 {
                    rb.rect(0.73, 0.765, 0.10, 2.10, sz, sz + 0.022, hinoki_dark);
                    sz += 0.14;
                }
                rb.rect(0.76, 0.84, 1.24, 1.29, 2.66, 3.44, brass);
                // Sculpted walnut coffee table + ceramic tray + cream bouclé lounge chair.
                rb.rect(2.15, 3.25, 0.30, 0.36, 2.62, 3.48, walnut);
                for (lx, lz) in [(2.26, 2.72), (3.12, 2.72), (2.26, 3.38), (3.12, 3.38)] {
                    rb.rect(lx, lx + 0.05, 0.04, 0.30, lz, lz + 0.05, walnut);
                }
                rb.rect(2.48, 2.92, 0.36, 0.39, 2.86, 3.20, porcelain);
                rb.rect(2.58, 2.74, 0.39, 0.50, 2.95, 3.10, terracotta);
                rb.rect(1.12, 1.88, 0.18, 0.42, 2.72, 3.52, linen);
                rb.rect(1.06, 1.28, 0.42, 0.84, 2.72, 3.52, linen);
                rb.rect(1.10, 1.88, 0.04, 0.18, 2.70, 2.76, walnut);
                rb.rect(1.10, 1.88, 0.04, 0.18, 3.48, 3.54, walnut);
            }

            // Built-in sunlit South window reading bench with cushions & recessed drawer pulls.
            rb.rect(2.75, w - 0.35, 0.04, 0.42, d - 0.96, d - 0.25, hinoki);
            rb.rect(2.79, w - 0.39, 0.42, 0.54, d - 0.94, d - 0.27, terracotta);
            rb.rect(2.94, 3.42, 0.54, 0.72, d - 0.66, d - 0.34, linen);
            rb.rect(w - 1.02, w - 0.54, 0.54, 0.72, d - 0.66, d - 0.34, sage);
            for bx in [3.75, 4.95, 6.15, 7.35] {
                rb.rect(bx, bx + 0.02, 0.08, 0.39, d - 0.975, d - 0.955, seam);
                rb.rect(bx - 0.48, bx - 0.26, 0.33, 0.36, d - 0.985, d - 0.96, brass);
            }

            // Drop-leaf oak desk (day) <-> intimate extended dining console (evening) + 2 chairs.
            let half_tw = if sleep { 0.72 } else { 0.48 };
            let tx = 5.65;
            let tz = 3.15;
            rb.rect(
                tx - half_tw,
                tx + half_tw,
                0.71,
                0.76,
                tz - 0.48,
                tz + 0.48,
                hinoki_dark,
            );
            for (lx, lz) in [
                (tx - half_tw + 0.08, tz - 0.40),
                (tx + half_tw - 0.13, tz - 0.40),
                (tx - half_tw + 0.08, tz + 0.35),
                (tx + half_tw - 0.13, tz + 0.35),
            ] {
                rb.rect(lx, lx + 0.05, 0.02, 0.71, lz, lz + 0.05, steel);
            }
            if !sleep {
                rb.rect(
                    tx - 0.22,
                    tx + 0.14,
                    0.76,
                    0.785,
                    tz - 0.16,
                    tz + 0.10,
                    steel,
                );
                rb.rect(
                    tx + 0.22,
                    tx + 0.31,
                    0.76,
                    0.85,
                    tz - 0.05,
                    tz + 0.04,
                    porcelain,
                );
            } else {
                rb.rect(
                    tx - 0.44,
                    tx - 0.18,
                    0.76,
                    0.79,
                    tz - 0.14,
                    tz + 0.14,
                    porcelain,
                );
                rb.rect(
                    tx + 0.18,
                    tx + 0.44,
                    0.76,
                    0.79,
                    tz - 0.14,
                    tz + 0.14,
                    porcelain,
                );
            }
            for cx in [tx - half_tw - 0.38, tx + half_tw + 0.06] {
                rb.rect(cx, cx + 0.38, 0.42, 0.46, tz - 0.20, tz + 0.20, walnut);
                rb.rect(
                    cx + 0.04,
                    cx + 0.09,
                    0.02,
                    0.42,
                    tz - 0.16,
                    tz + 0.16,
                    walnut,
                );
                rb.rect(
                    cx + 0.29,
                    cx + 0.34,
                    0.02,
                    0.42,
                    tz - 0.16,
                    tz + 0.16,
                    walnut,
                );
            }
            rb.brass_pendant(tx, 1.96, 2.98, tz, 0.22);

            // Framed abstract editorial artwork + lush indoor ficus accent near sunlit east bay.
            rb.framed_art_north(4.90, 5.75, 1.92, 2.54, 0.82, terracotta);
            rb.indoor_tree(w - 0.88, 0.02, 2.28, 0.26, 1.48, terracotta);
            rb.indoor_tree(w - 0.92, 0.02, d - 1.38, 0.19, 0.92, porcelain);

            // Grounded stainless espresso machine & moka pot strictly on y = FLOOR + 0.92 m.
            let counter_rot = Quat::from_rotation_y(0.0);
            output.interior_imports.push(ImportedFixture {
                path: r2_props::COFFEE_MACHINE,
                pose: Transform::from_translation(base + Vec3::new(5.55, 0.92, 0.78))
                    .with_rotation(counter_rot),
            });
            output.interior_imports.push(ImportedFixture {
                path: r2_props::MOKA_POT,
                pose: Transform::from_translation(base + Vec3::new(5.12, 0.92, 0.84))
                    .with_rotation(counter_rot),
            });

            output.interior_lights.extend([
                work_block::office::Light {
                    position: base + Vec3::new(4.35, 1.62, 1.15),
                    lumens: 1_900.0 * light_gain,
                    range: 7.5,
                },
                work_block::office::Light {
                    position: base + Vec3::new(tx, 1.88, tz),
                    lumens: 2_300.0 * light_gain,
                    range: 9.0,
                },
                work_block::office::Light {
                    position: base + Vec3::new(1.55, 1.75, 3.05),
                    lumens: 1_650.0 * light_gain,
                    range: 7.0,
                },
            ]);
        }
        NtsMicroKind::SplitPlinthFlat => {
            let mut rb = RoomBuilder {
                mesh: &mut output.cutaway,
                base,
            };
            let wall_plaster = color([0.93, 0.90, 0.85], 1.0);
            let ext_brick = color([0.48, 0.45, 0.42], 1.0);
            let gum = color([0.76, 0.56, 0.36], 1.0);
            let gum_dark = color([0.58, 0.41, 0.25], 1.0);
            let seam = color([0.20, 0.16, 0.12], 1.0);
            let sage = color([0.42, 0.53, 0.46], 1.0);
            let terracotta = color([0.74, 0.35, 0.23], 1.0);
            let terrazzo = color([0.88, 0.86, 0.82], 1.0);
            let led_warm = color([1.0, 0.88, 0.62], 1.0);
            let brass = color([0.82, 0.67, 0.35], 1.0);
            let steel = color([0.15, 0.16, 0.18], 1.0);
            let porcelain = color([0.96, 0.95, 0.93], 1.0);
            let linen = color([0.94, 0.92, 0.88], 1.0);

            draw_shell(&mut rb, w, d, 3.16, wall_plaster, ext_brick, 0.95, 2.02);
            // Continuous speckled terrazzo floor tying living, dining & kitchen into one calm plane.
            rb.floor_quad(
                0.22,
                w - 0.22,
                0.015,
                0.22,
                d - 0.22,
                terrazzo,
                Surface::ApartmentLobbyTerrazzo,
            );

            // North-West 0.48 m raised spotted-gum oak joinery plinth with glowing 2700 K toe-kick.
            let px1 = 5.45;
            let pz1 = 4.42;
            let ph = 0.48;
            rb.rect(0.24, px1 - 0.14, 0.0, 0.11, 0.24, pz1 - 0.14, seam);
            // Continuous floating LED strip tucked right inside the south & east toe-kick reveals.
            rb.rect(
                0.32,
                px1 - 0.10,
                0.04,
                0.11,
                pz1 - 0.15,
                pz1 - 0.06,
                led_warm,
            );
            rb.rect(
                px1 - 0.15,
                px1 - 0.06,
                0.04,
                0.11,
                0.32,
                pz1 - 0.10,
                led_warm,
            );
            rb.rect(0.24, px1, 0.11, ph, 0.24, pz1, gum);
            rb.floor_quad(
                0.26,
                px1 - 0.02,
                ph + 0.008,
                0.26,
                pz1 - 0.02,
                color([0.82, 0.64, 0.43], 1.0),
                Surface::LivingParquet,
            );
            // Recessed under-plinth storage drawer bays with brushed-brass finger pulls.
            for dx in [1.45, 2.65, 3.85] {
                rb.rect(
                    dx,
                    dx + 0.02,
                    0.14,
                    ph - 0.04,
                    pz1 - 0.01,
                    pz1 + 0.015,
                    seam,
                );
                rb.rect(
                    dx - 0.72,
                    dx - 0.40,
                    ph - 0.10,
                    ph - 0.07,
                    pz1,
                    pz1 + 0.028,
                    brass,
                );
            }
            for dz in [1.55, 2.85] {
                rb.rect(
                    px1 - 0.01,
                    px1 + 0.015,
                    0.14,
                    ph - 0.04,
                    dz,
                    dz + 0.02,
                    seam,
                );
                rb.rect(
                    px1,
                    px1 + 0.028,
                    ph - 0.10,
                    ph - 0.07,
                    dz - 0.76,
                    dz - 0.44,
                    brass,
                );
            }
            // Wide inviting timber entry step linking sunken terrazzo to elevated oak stage.
            rb.rect(4.12, 5.42, 0.02, ph * 0.50, pz1, pz1 + 0.44, gum_dark);

            // Low architectural timber platform bed on plinth + walnut headboard + reading desk + Akari lamp.
            rb.rect(
                0.92,
                3.68,
                ph + 0.01,
                ph + 0.035,
                0.74,
                3.32,
                color([0.86, 0.83, 0.76], 1.0),
            );
            rb.rect(0.26, 0.44, ph, ph + 1.04, 0.78, 3.02, gum_dark);
            rb.rect(0.44, 0.50, ph + 0.92, ph + 0.98, 0.92, 2.88, led_warm);
            rb.rect(0.46, 2.84, ph + 0.03, ph + 0.22, 0.96, 2.74, gum_dark);
            rb.rect(0.54, 2.76, ph + 0.22, ph + 0.44, 1.04, 2.66, linen);
            rb.rect(1.36, 2.78, ph + 0.42, ph + 0.53, 1.02, 2.68, sage);
            rb.rect(2.22, 2.70, ph + 0.51, ph + 0.58, 1.02, 2.68, terracotta);
            rb.rect(0.66, 1.12, ph + 0.44, ph + 0.62, 1.14, 1.78, porcelain);
            rb.rect(0.66, 1.12, ph + 0.44, ph + 0.62, 1.92, 2.56, porcelain);
            // Warm sunlit study desk along west edge of plinth + glowing Akari paper floor lantern.
            rb.rect(0.26, 1.12, ph + 0.68, ph + 0.74, 3.16, 4.24, gum_dark);
            rb.rect(0.44, 0.82, ph + 0.74, ph + 0.77, 3.52, 3.92, steel);
            rb.rect(1.18, 1.62, ph + 0.42, ph + 0.46, 3.46, 3.92, gum);
            rb.rect(1.24, 1.56, ph + 0.02, ph + 0.42, 3.52, 3.86, steel);
            rb.rect(3.82, 4.24, ph + 0.04, ph + 0.94, 0.72, 1.14, led_warm);
            rb.framed_art_north(1.65, 2.95, 1.72, 2.48, 0.24, terracotta);

            // L-shaped overhead black steel track + vertical oiled-oak acoustic slats + sliding fluted glass!
            let track_y = ph + 2.26;
            rb.rect(
                0.24,
                px1 + 0.04,
                track_y,
                track_y + 0.07,
                pz1 - 0.06,
                pz1 + 0.06,
                steel,
            );
            rb.rect(
                px1 - 0.06,
                px1 + 0.06,
                track_y,
                track_y + 0.07,
                0.24,
                pz1 + 0.04,
                steel,
            );
            // Fixed end acoustic oak slat bands (stunning rhythmic shadow detail in cutaway!).
            let mut sx = 0.40;
            while sx < 1.52 {
                rb.rect(
                    sx,
                    sx + 0.048,
                    ph,
                    track_y,
                    pz1 - 0.04,
                    pz1 + 0.04,
                    gum_dark,
                );
                sx += 0.105;
            }
            let mut sz = 0.40;
            while sz < 1.52 {
                rb.rect(
                    px1 - 0.04,
                    px1 + 0.04,
                    ph,
                    track_y,
                    sz,
                    sz + 0.048,
                    gum_dark,
                );
                sz += 0.105;
            }
            if sleep {
                // Closed translucent fluted-glass sanctuary wrapping both sides of the oak plinth.
                rb.fluted_leaf_z(1.56, 2.86, ph + 0.02, track_y, pz1 - 0.01);
                rb.fluted_leaf_z(2.84, 4.14, ph + 0.02, track_y, pz1 + 0.03);
                rb.fluted_leaf_x(px1 - 0.01, ph + 0.02, track_y, 1.56, 3.00);
                rb.fluted_leaf_x(px1 + 0.03, ph + 0.02, track_y, 2.98, 4.38);
            } else {
                // Stacked neatly open during daytime for uninterrupted diagonal sightline!
                rb.fluted_leaf_z(1.54, 2.48, ph + 0.02, track_y, pz1 - 0.02);
                rb.fluted_leaf_x(px1 - 0.02, ph + 0.02, track_y, 1.54, 2.48);
            }

            // North-East matte eucalyptus-sage pocket wet-room box (hidden off entry diagonal).
            let bx0 = 5.88;
            let bz1 = 2.66;
            rb.floor_quad(
                bx0 + 0.06,
                w - 0.26,
                0.032,
                0.26,
                bz1 - 0.06,
                color([0.46, 0.47, 0.46], 1.0),
                Surface::Terrazzo,
            );
            rb.rect(bx0, bx0 + 0.12, 0.0, 2.74, 0.24, bz1, sage);
            rb.rect(bx0, bx0 + 1.48, 0.0, 2.74, bz1 - 0.12, bz1, sage);
            rb.rect(bx0 + 2.42, w - 0.24, 0.0, 2.74, bz1 - 0.12, bz1, sage);
            rb.rect(bx0 + 1.48, bx0 + 2.42, 2.26, 2.74, bz1 - 0.12, bz1, sage);
            rb.rect(bx0 + 0.45, bx0 + 1.42, 0.56, 0.84, 0.36, 0.86, gum);
            rb.rect(bx0 + 0.62, bx0 + 1.24, 0.84, 0.96, 0.42, 0.78, porcelain);
            rb.rect(bx0 + 0.64, bx0 + 1.22, 1.18, 1.82, 0.26, 0.31, led_warm);
            rb.rect(w - 1.15, w - 0.64, 0.04, 0.42, 0.38, 0.94, porcelain);
            rb.fluted_leaf_x(w - 1.52, 0.04, 2.18, 0.28, 1.45);
            rb.framed_art_north(bx0 + 0.24, bx0 + 1.24, 1.45, 2.22, bz1, brass);

            // East monolithic terrazzo-and-gum island espresso kitchen + sage tall pantry + 3 brass pendants.
            rb.rect(w - 0.94, w - 0.26, 0.0, 2.28, 2.86, 4.92, sage);
            rb.rect(w - 0.95, w - 0.92, 0.08, 2.24, 3.88, 3.91, seam);
            let ix0 = 6.32;
            let ix1 = 7.46;
            let iz0 = 3.35;
            let iz1 = 5.75;
            rb.rect(ix0, ix1, 0.0, 0.86, iz0, iz1, gum);
            let mut flz = iz0 + 0.08;
            while flz < iz1 - 0.05 {
                rb.rect(ix0 - 0.025, ix0, 0.04, 0.84, flz, flz + 0.045, gum_dark);
                flz += 0.10;
            }
            rb.rect(
                ix0 - 0.16,
                ix1 + 0.08,
                0.86,
                0.94,
                iz0 - 0.08,
                iz1 + 0.08,
                terrazzo,
            );
            rb.rect(ix0 + 0.24, ix1 - 0.24, 0.92, 0.955, 3.62, 4.30, steel);
            for bz in [3.95, 5.15] {
                rb.rect(
                    ix0 - 0.56,
                    ix0 - 0.22,
                    0.62,
                    0.68,
                    bz - 0.17,
                    bz + 0.17,
                    terracotta,
                );
                rb.rect(
                    ix0 - 0.42,
                    ix0 - 0.36,
                    0.02,
                    0.62,
                    bz - 0.03,
                    bz + 0.03,
                    steel,
                );
            }
            for pz in [3.75, 4.55, 5.35] {
                rb.brass_pendant((ix0 + ix1) * 0.5, 2.02, 3.08, pz, 0.16);
            }

            // South sunken living / vinyl listening nook.
            rb.rect(
                1.95,
                5.45,
                0.016,
                0.042,
                5.20,
                d - 0.48,
                color([0.87, 0.83, 0.76], 1.0),
            );
            rb.rect(2.35, 4.85, 0.12, 0.44, 5.56, 6.46, terracotta);
            rb.rect(2.35, 4.85, 0.44, 0.82, 6.24, 6.50, terracotta);
            rb.rect(2.58, 3.16, 0.44, 0.68, 5.96, 6.26, linen);
            rb.rect(4.06, 4.62, 0.44, 0.68, 5.96, 6.26, sage);
            // Curved walnut vinyl credenza + turntable platter + colorful LP record sleeve row.
            rb.rect(5.85, 7.65, 0.14, 0.64, d - 0.92, d - 0.34, gum_dark);
            rb.rect(6.10, 6.62, 0.64, 0.72, d - 0.82, d - 0.44, steel);
            rb.rect(6.18, 6.50, 0.72, 0.745, d - 0.76, d - 0.50, porcelain);
            for (ri, rcol) in [terracotta, sage, brass, linen].into_iter().enumerate() {
                let rx = 6.76 + ri as f32 * 0.08;
                rb.rect(rx, rx + 0.055, 0.64, 0.94, d - 0.80, d - 0.48, rcol);
            }
            // Lush architectural olive/ficus trees flanking sunlight & entry diagonal.
            rb.indoor_tree(8.42, 0.02, 6.38, 0.29, 1.66, terracotta);
            rb.indoor_tree(0.88, 0.02, 5.38, 0.22, 1.18, porcelain);

            output.interior_imports.push(ImportedFixture {
                path: r2_props::COFFEE_MACHINE,
                pose: Transform::from_translation(base + Vec3::new(6.88, 0.94, 5.05))
                    .with_rotation(Quat::from_rotation_y(-FRAC_PI_2)),
            });
            output.interior_imports.push(ImportedFixture {
                path: r2_props::RADIO_FIXTURE,
                pose: Transform::from_translation(base + Vec3::new(7.28, 0.64, d - 0.64))
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
            });

            output.interior_lights.extend([
                work_block::office::Light {
                    position: base + Vec3::new(4.02, ph + 0.96, 0.94),
                    lumens: 1_850.0 * light_gain,
                    range: 8.5,
                },
                work_block::office::Light {
                    position: base + Vec3::new((ix0 + ix1) * 0.5, 1.94, 4.55),
                    lumens: 2_600.0 * light_gain,
                    range: 9.5,
                },
                work_block::office::Light {
                    position: base + Vec3::new(3.60, 0.34, pz1 + 0.32),
                    lumens: 1_350.0 * light_gain,
                    range: 6.5,
                },
            ]);
        }
    }

    output
}
