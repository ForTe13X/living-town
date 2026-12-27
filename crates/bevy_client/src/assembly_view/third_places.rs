//! Signature Oldenburg "third place" showcase renderer (Report 16 §4.3, Phase `v8a`).
//!
//! Provides paired roof-on exterior shells (`output.exterior.ground`) and richly furnished cutaway
//! interiors (`output.cutaway` + socket-grounded `output.interior_imports` + warm `interior_lights`)
//! for `ThirdPlaceKind::Cafe` (12×9 m *Corner Roastery Cafe*) and `ThirdPlaceKind::TavernPub`
//! (14×10 m *Oak & Brass Tavern*), plus the open-air `ThirdPlaceKind::CivicPlaza` (16×16 m
//! *Civic Commons Plaza* with central tiered stone fountain, layered corner shade trees, pergola
//! benches, globe lamps, and civic clock pillar).

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

use crate::Lod;
use bevy::prelude::*;
use sandbox_world::Sandbox;
use worldgen::{
    ChunkCoord,
    regional::{ThirdPlaceKind, ThirdPlaceSite},
};

use super::signage::{DiegeticSign, SignStyle};
use super::{
    Batch, FLOOR, ImportedFixture, Surface, Tint, color, facade::BuildingGeometry, ground,
    r2_props, work_block,
};
use crate::scene_kit::fixture_catalog::grounded_prop_y;

/// Path to the imported Civic Plaza corner shade tree that receives ArchViz sightline Bayer dither.
pub(super) const PLAZA_LINDEN_TREE_PATH: &str = "kits/models/urban_plaza_linden_tree.glb";

/// Compute the render-local `(position, rotation)` for the live swappable `OPEN`/`CLOSED` door
/// status plaque on an enclosed third-place venue (`Cafe` / `TavernPub`; `None` for open-air plazas).
pub(super) fn status_plaque_anchor(
    site: &ThirdPlaceSite,
    origin: worldgen::Point,
    base_y: f32,
) -> Option<(Vec3, Quat)> {
    if site.kind.is_open_air() {
        return None;
    }
    let (wi, di) = site.kind.footprint_m();
    let w = wi as f32;
    let d = di as f32;
    let base = ground(site.min) - ground(origin) + Vec3::new(-0.5, base_y + FLOOR, -0.5);
    Some((
        base + Vec3::new((w * 0.5 + 1.24).min(w - 0.65), 1.92, d + 0.145),
        Quat::IDENTITY,
    ))
}

struct Builder<'a> {
    mesh: &'a mut Batch,
    base: Vec3,
}

impl Builder<'_> {
    #[inline]
    fn rect(&mut self, x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32, tint: Tint) {
        let sx = (x1 - x0).abs();
        let sy = (y1 - y0).abs();
        let sz = (z1 - z0).abs();
        if sx < 1e-4 || sy < 1e-4 || sz < 1e-4 {
            return;
        }
        let center = self.base + Vec3::new((x0 + x1) * 0.5, (y0 + y1) * 0.5, (z0 + z1) * 0.5);
        let size = Vec3::new(sx, sy, sz);
        if sx >= 0.42 || sy >= 0.42 || sz >= 0.42 {
            let luma = 0.2126 * tint[0] + 0.7152 * tint[1] + 0.0722 * tint[2];
            let surface = if luma > 0.68 {
                Surface::UpperLimewash
            } else if tint[0] > tint[2] * 1.45 && tint[0] > tint[1] * 1.25 {
                Surface::Brick
            } else if tint[0] > tint[2] * 1.2 {
                Surface::Oak
            } else {
                Surface::ResidentialLimestone
            };
            self.mesh.surface_box(center, size, tint, surface);
        } else {
            self.mesh.surface_box(center, size, tint, Surface::Concrete);
        }
    }

    #[inline]
    fn up_quad(&mut self, x0: f32, x1: f32, y: f32, z0: f32, z1: f32, tint: Tint, s: Surface) {
        // Counter-clockwise when viewed from +Y so the face normal points straight up.
        let p0 = self.base + Vec3::new(x0, y, z0);
        let p1 = self.base + Vec3::new(x0, y, z1);
        let p2 = self.base + Vec3::new(x1, y, z1);
        let p3 = self.base + Vec3::new(x1, y, z0);
        self.mesh.surface_face([p0, p1, p2, p3], tint, s);
    }

    #[inline]
    fn surface_tapered(
        &mut self,
        base: Vec3,
        size: Vec3,
        top_scale: f32,
        tint: Tint,
        surface: Surface,
    ) {
        let x = 0.5 * size.x;
        let z = 0.5 * size.z;
        let ring = [
            Vec3::new(-x, 0.0, -z),
            Vec3::new(-x, 0.0, z),
            Vec3::new(x, 0.0, z),
            Vec3::new(x, 0.0, -z),
        ];
        self.mesh.surface_prism(
            ring.map(|p| base + p),
            ring.map(|p| base + Vec3::Y * size.y + p * top_scale),
            tint,
            surface,
        );
    }

    #[inline]
    fn octagonal_up_disc(
        &mut self,
        cx: f32,
        cz: f32,
        y: f32,
        apothem: f32,
        tint: Tint,
        surface: Surface,
    ) {
        // Matches octagonal basin rim segments placed at `ang = (i + 0.5) * TAU / 8`, whose
        // 8 interior corners sit at `theta = k * TAU / 8` with circumradius `apothem / cos(PI/8)`.
        let r_vert = apothem / (std::f32::consts::PI / 8.0).cos();
        let center = self.base + Vec3::new(cx, y, cz);
        let mid_verts: [Vec3; 8] = std::array::from_fn(|k| {
            let a = (k as f32) * TAU / 8.0;
            self.base
                + Vec3::new(
                    cx + a.sin() * (r_vert * 0.5),
                    y,
                    cz + a.cos() * (r_vert * 0.5),
                )
        });
        let verts: [Vec3; 8] = std::array::from_fn(|k| {
            let a = (k as f32) * TAU / 8.0;
            self.base + Vec3::new(cx + a.sin() * r_vert, y, cz + a.cos() * r_vert)
        });
        for k in 0..4 {
            let i0 = k * 2;
            let i1 = i0 + 1;
            let i2 = (i0 + 2) % 8;
            // Inner octagon ring (`0..0.5 * r_vert`), CCW from +Y -> +Y upward normal.
            self.mesh.surface_face(
                [center, mid_verts[i0], mid_verts[i1], mid_verts[i2]],
                tint,
                surface,
            );
        }
        for k in 0..8 {
            let n = (k + 1) % 8;
            // Outer subdivided octagon ring (`0.5..1.0 * r_vert`) conforms cleanly to local DEM curvature.
            self.mesh.surface_face(
                [mid_verts[k], verts[k], verts[n], mid_verts[n]],
                tint,
                surface,
            );
        }
    }

    #[inline]
    fn circular_up_disc_16(
        &mut self,
        cx: f32,
        cz: f32,
        y: f32,
        radius: f32,
        tint: Tint,
        surface: Surface,
    ) {
        let center = self.base + Vec3::new(cx, y, cz);
        let verts: [Vec3; 16] = std::array::from_fn(|k| {
            let a = (k as f32) * TAU / 16.0;
            self.base + Vec3::new(cx + a.sin() * radius, y, cz + a.cos() * radius)
        });
        for k in 0..8 {
            let i0 = k * 2;
            let i1 = i0 + 1;
            let i2 = (i0 + 2) % 16;
            self.mesh
                .surface_face([center, verts[i0], verts[i1], verts[i2]], tint, surface);
        }
    }

    /// Emit a mitered 8-sided octagonal masonry ring prism between apothems `[a_in, a_out]`
    /// and elevations `[y0, y1]` with crisp 45-degree architectural corner miters (zero box
    /// overlap Z-fighting at corners).
    #[allow(clippy::too_many_arguments)]
    fn octagonal_mitered_ring_prism(
        &mut self,
        cx: f32,
        cz: f32,
        a_in: f32,
        a_out: f32,
        y0: f32,
        y1: f32,
        tint: Tint,
        surface: Surface,
        emit_top: bool,
        emit_bottom: bool,
    ) {
        const COS_PI_8: f32 = 0.923_879_5;
        let r_in = a_in / COS_PI_8;
        let r_out = a_out / COS_PI_8;
        let ring = |r: f32, y: f32| -> [Vec3; 8] {
            std::array::from_fn(|k| {
                let a = (k as f32) * TAU / 8.0;
                self.base + Vec3::new(cx + a.sin() * r, y, cz + a.cos() * r)
            })
        };
        let in_b = ring(r_in, y0);
        let in_t = ring(r_in, y1);
        let out_b = ring(r_out, y0);
        let out_t = ring(r_out, y1);
        for k in 0..8 {
            let n = (k + 1) % 8;
            // Outer vertical wall (+radial normal)
            self.mesh
                .surface_face([out_b[k], out_b[n], out_t[n], out_t[k]], tint, surface);
            // Inner vertical wall (-radial normal)
            self.mesh
                .surface_face([in_b[k], in_t[k], in_t[n], in_b[n]], tint, surface);
            if emit_top {
                // Top horizontal ring (+Y normal)
                self.mesh
                    .surface_face([in_t[k], out_t[k], out_t[n], in_t[n]], tint, surface);
            }
            if emit_bottom {
                // Underside soffit (-Y normal)
                self.mesh
                    .surface_face([in_b[k], in_b[n], out_b[n], out_b[k]], tint, surface);
            }
        }
    }

    /// Emit a mitered 8-sided chamfered octagonal coping crown sloping cleanly from bottom
    /// apothems `[a_in_bot, a_out_bot]` at `y0` to narrower top crown `[a_in_top, a_out_top]`
    /// at `y1` with crisp sky-catching outer/inner bevel facets.
    #[allow(clippy::too_many_arguments)]
    fn octagonal_chamfered_coping_crown(
        &mut self,
        cx: f32,
        cz: f32,
        a_in_bot: f32,
        a_out_bot: f32,
        a_in_top: f32,
        a_out_top: f32,
        y0: f32,
        y1: f32,
        bevel_tint: Tint,
        top_tint: Tint,
        surface: Surface,
    ) {
        const COS_PI_8: f32 = 0.923_879_5;
        let ring = |a: f32, y: f32| -> [Vec3; 8] {
            let r = a / COS_PI_8;
            std::array::from_fn(|k| {
                let ang = (k as f32) * TAU / 8.0;
                self.base + Vec3::new(cx + ang.sin() * r, y, cz + ang.cos() * r)
            })
        };
        let in_b = ring(a_in_bot, y0);
        let out_b = ring(a_out_bot, y0);
        let in_t = ring(a_in_top, y1);
        let out_t = ring(a_out_top, y1);
        for k in 0..8 {
            let n = (k + 1) % 8;
            // Outer 45-degree chamfer bevel (+radial, +Y)
            self.mesh.surface_face(
                [out_b[k], out_b[n], out_t[n], out_t[k]],
                bevel_tint,
                surface,
            );
            // Inner 45-degree chamfer bevel (-radial, +Y)
            self.mesh
                .surface_face([in_b[k], in_t[k], in_t[n], in_b[n]], bevel_tint, surface);
            // Flat coping top crown (+Y)
            self.mesh
                .surface_face([in_t[k], out_t[k], out_t[n], in_t[n]], top_tint, surface);
        }
    }

    /// Build a smooth 20-sided circular blackened-steel tree-island planter drum rising cleanly
    /// out of a reflecting water basin with a `0.18 m` capillary wet-stone darkening collar above
    /// `water_y` and a crisp stepped overhanging coping lip.
    #[allow(clippy::too_many_arguments)]
    fn circular_dark_planter_drum(
        &mut self,
        cx: f32,
        cz: f32,
        radius: f32,
        y_bot: f32,
        water_y: f32,
        y_top: f32,
        wall_tint: Tint,
        rim_tint: Tint,
        soil_tint: Tint,
    ) {
        const SIDES: usize = 20;
        let wall_h = (y_top - y_bot).max(0.08);
        let wall_cy = 0.5 * (y_bot + y_top);
        let seg_len = 2.0 * radius * (std::f32::consts::PI / SIDES as f32).tan() + 0.016;
        let wet_stone = color([0.045, 0.052, 0.062], 1.0);
        let damp_stone = color([0.082, 0.092, 0.108], 1.0);
        let crown_tint = color([0.33, 0.36, 0.41], 1.0);
        // `0.18 m` capillary wet-stone darkening collar spanning cleanly across & above `water_y`
        // (two stacked disjoint bands proud by 5 mm outside the drum wall for zero Z-fighting).
        let wet_y0 = (y_top - 0.182).max(y_bot + 0.006);
        let wet_mid = (water_y + 0.048).clamp(wet_y0 + 0.04, y_top - 0.032);
        let wet_y1 = (wet_y0 + 0.180).min(y_top - 0.004);
        let r_wet = radius + 0.032;
        let wet_seg_len = 2.0 * r_wet * (std::f32::consts::PI / SIDES as f32).tan() + 0.012;
        for i in 0..SIDES {
            let ang = (i as f32 + 0.5) * TAU / SIDES as f32;
            let px = cx + ang.sin() * radius;
            let pz = cz + ang.cos() * radius;
            let wx = cx + ang.sin() * r_wet;
            let wz = cz + ang.cos() * r_wet;
            let rot = Quat::from_rotation_y(ang);
            self.mesh.surface_oriented_box(
                self.base + Vec3::new(px, wall_cy, pz),
                Vec3::new(seg_len, wall_h, 0.056),
                rot,
                wall_tint,
                Surface::TowerDressedStone,
            );
            // Lower saturated wet-stone meniscus band hugging the waterline.
            self.mesh.surface_oriented_box(
                self.base + Vec3::new(wx, 0.5 * (wet_y0 + wet_mid), wz),
                Vec3::new(wet_seg_len, (wet_mid - wet_y0).max(0.02), 0.008),
                rot,
                wet_stone,
                Surface::TowerDressedStone,
            );
            // Upper capillary wicking damp-stone band rising toward the rolled rim.
            if wet_y1 > wet_mid + 0.006 {
                self.mesh.surface_oriented_box(
                    self.base + Vec3::new(wx, 0.5 * (wet_mid + wet_y1), wz),
                    Vec3::new(wet_seg_len, wet_y1 - wet_mid, 0.007),
                    rot,
                    damp_stone,
                    Surface::TowerDressedStone,
                );
            }
            // Stepped overhanging blackened-steel rolled coping rim + upper bevel cap.
            self.mesh.surface_oriented_box(
                self.base + Vec3::new(px, y_top + 0.009, pz),
                Vec3::new(seg_len + 0.012, 0.022, 0.092),
                rot,
                rim_tint,
                Surface::TowerDressedStone,
            );
            self.mesh.surface_oriented_box(
                self.base + Vec3::new(px, y_top + 0.025, pz),
                Vec3::new(seg_len + 0.006, 0.010, 0.072),
                rot,
                crown_tint,
                Surface::TowerDressedStone,
            );
        }
        self.circular_up_disc_16(
            cx,
            cz,
            y_top - 0.016,
            (radius - 0.032).max(0.12),
            soil_tint,
            Surface::GardenMulch,
        );
    }

    /// Emit a sleek 8-sided tapered vertical cylinder shaft/sleeve on a textured PBR surface.
    #[allow(clippy::too_many_arguments)]
    fn octagonal_cylinder(
        &mut self,
        cx: f32,
        cz: f32,
        y0: f32,
        y1: f32,
        r_bot: f32,
        r_top: f32,
        tint: Tint,
        surface: Surface,
    ) {
        const SIDES: usize = 8;
        for k in 0..SIDES {
            let a0 = (k as f32) * TAU / SIDES as f32;
            let a1 = ((k + 1) % SIDES) as f32 * TAU / SIDES as f32;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let b0 = self.base + Vec3::new(cx + c0 * r_bot, y0, cz + s0 * r_bot);
            let b1 = self.base + Vec3::new(cx + c1 * r_bot, y0, cz + s1 * r_bot);
            let t0 = self.base + Vec3::new(cx + c0 * r_top, y1, cz + s0 * r_top);
            let t1 = self.base + Vec3::new(cx + c1 * r_top, y1, cz + s1 * r_top);
            // Outward CCW winding in Bevy Y-up `(cos a, y, sin a)`: (t0-b0) x (t1-b0) = +Y x +tangent = +radial.
            self.mesh.surface_face([b0, t0, t1, b1], tint, surface);
        }
    }

    /// Emit a low architectural blackened-steel courtyard path bollard with recessed dark
    /// contact AO plinth skirt, brushed-bronze reflector collar, recessed warm-amber diffuser
    /// band (`Surface::ClinicalPlaster`), 4 anti-glare steel louver fins, and overhanging rain hood.
    #[allow(clippy::too_many_arguments)]
    fn courtyard_path_bollard(
        &mut self,
        bx: f32,
        bz: f32,
        y0: f32,
        total_h: f32,
        coping_collar_y: Option<f32>,
        steel: Tint,
        steel_rim: Tint,
        bronze: Tint,
        diffuser_tint: Tint,
    ) {
        let contact_ao = color([0.055, 0.060, 0.070], 1.0);
        let shaft_h = (total_h - 0.235).max(0.32);
        let diff_y0 = y0 + 0.044 + shaft_h;
        let diff_y1 = diff_y0 + 0.132;
        // Subtle dark recessed contact AO shadow plinth skirt grounding the bollard onto stone.
        self.mesh.surface_box(
            self.base + Vec3::new(bx, y0 + 0.007, bz),
            Vec3::new(0.204, 0.014, 0.204),
            contact_ao,
            Surface::TowerDressedStone,
        );
        // Heavy dark-steel anchor footplate cleanly above the contact AO skirt.
        self.mesh.surface_box(
            self.base + Vec3::new(bx, y0 + 0.029, bz),
            Vec3::new(0.172, 0.030, 0.172),
            steel,
            Surface::TowerDressedStone,
        );
        // Sleek 8-sided tapered blackened-steel lower column.
        self.octagonal_cylinder(
            bx,
            bz,
            y0 + 0.044,
            diff_y0,
            0.068,
            0.062,
            steel,
            Surface::TowerDressedStone,
        );
        // When anchored on the elevated basin coping crown, add a recessed dark contact AO skirt
        // & bolted mounting collar flush at the coping top so the post reads firmly seated.
        if let Some(cy) = coping_collar_y {
            self.mesh.surface_box(
                self.base + Vec3::new(bx, cy + 0.006, bz),
                Vec3::new(0.174, 0.012, 0.174),
                contact_ao,
                Surface::TowerDressedStone,
            );
            self.mesh.surface_box(
                self.base + Vec3::new(bx, cy + 0.020, bz),
                Vec3::new(0.152, 0.016, 0.152),
                steel,
                Surface::TowerDressedStone,
            );
        }
        // Brushed-bronze lower optical reflector collar.
        self.mesh.surface_box(
            self.base + Vec3::new(bx, diff_y0 + 0.008, bz),
            Vec3::new(0.146, 0.022, 0.146),
            bronze,
            Surface::TowerDressedStone,
        );
        // Recessed warm-amber frosted diffuser cylinder (`Surface::ClinicalPlaster` — neutral matte
        // albedo unaffected by rain darkening or facade dirt-skirts; paired with live `lamp_bulb` sleeve).
        self.octagonal_cylinder(
            bx,
            bz,
            diff_y0 + 0.016,
            diff_y1,
            0.052,
            0.052,
            diffuser_tint,
            Surface::ClinicalPlaster,
        );
        // 4 slender vertical blackened-steel anti-glare louver fins framing the recessed amber band.
        let fin_cy = 0.5 * (diff_y0 + 0.012 + diff_y1 + 0.004);
        let fin_h = (diff_y1 - diff_y0) + 0.006;
        for f in 0..4 {
            let a = (f as f32) * FRAC_PI_2 + FRAC_PI_4;
            let rot = Quat::from_rotation_y(-a);
            self.mesh.surface_oriented_box(
                self.base + Vec3::new(bx + a.cos() * 0.060, fin_cy, bz + a.sin() * 0.060),
                Vec3::new(0.022, fin_h, 0.014),
                rot,
                steel,
                Surface::TowerDressedStone,
            );
        }
        // Overhanging beveled blackened-steel rain hood & top crown cap.
        self.mesh.surface_box(
            self.base + Vec3::new(bx, diff_y1 + 0.022, bz),
            Vec3::new(0.172, 0.044, 0.172),
            steel_rim,
            Surface::TowerDressedStone,
        );
        self.mesh.surface_box(
            self.base + Vec3::new(bx, diff_y1 + 0.052, bz),
            Vec3::new(0.132, 0.018, 0.132),
            steel,
            Surface::TowerDressedStone,
        );
    }

    #[inline]
    fn quad_ccw(&mut self, pts: [Vec3; 4], tint: Tint, s: Surface) {
        self.mesh.surface_face(
            [
                self.base + pts[0],
                self.base + pts[1],
                self.base + pts[2],
                self.base + pts[3],
            ],
            tint,
            s,
        );
    }

    #[inline]
    fn facade_glass_south(&mut self, x0: f32, x1: f32, y0: f32, y1: f32, z: f32, tint: Tint) {
        let bot = color([tint[0] * 0.78, tint[1] * 0.78, tint[2] * 0.78], 1.0);
        self.mesh.projected_surface_face_colors(
            [
                self.base + Vec3::new(x0, y0, z),
                self.base + Vec3::new(x1, y0, z),
                self.base + Vec3::new(x1, y1, z),
                self.base + Vec3::new(x0, y1, z),
            ],
            [bot, bot, tint, tint],
            Surface::FacadeGlass,
            super::surfaces::SurfaceProjection {
                origin: self.base + Vec3::new(x0, y1, z),
                u: Vec3::X,
                v: Vec3::NEG_Y,
            },
        );
    }

    #[inline]
    fn facade_glass_east(&mut self, x: f32, y0: f32, y1: f32, z0: f32, z1: f32, tint: Tint) {
        let bot = color([tint[0] * 0.78, tint[1] * 0.78, tint[2] * 0.78], 1.0);
        self.mesh.projected_surface_face_colors(
            [
                self.base + Vec3::new(x, y0, z1),
                self.base + Vec3::new(x, y0, z0),
                self.base + Vec3::new(x, y1, z0),
                self.base + Vec3::new(x, y1, z1),
            ],
            [bot, bot, tint, tint],
            Surface::FacadeGlass,
            super::surfaces::SurfaceProjection {
                origin: self.base + Vec3::new(x, y1, z1),
                u: Vec3::NEG_Z,
                v: Vec3::NEG_Y,
            },
        );
    }

    #[inline]
    fn tri_ccw(&mut self, a: Vec3, b: Vec3, c: Vec3, tint: Tint) {
        self.mesh.face(
            [self.base + a, self.base + b, self.base + c, self.base + c],
            tint,
        );
    }

    fn pendant(&mut self, x: f32, y_shade: f32, y_ceil: f32, z: f32, r: f32, shade: Tint) {
        let cord = color([0.14, 0.14, 0.15], 1.0);
        let glow = color([1.0, 0.90, 0.64], 1.0);
        self.rect(
            x - 0.015,
            x + 0.015,
            y_shade + 0.12,
            y_ceil,
            z - 0.015,
            z + 0.015,
            cord,
        );
        self.mesh.tapered(
            self.base + Vec3::new(x, y_shade, z),
            Vec3::new(r * 2.0, 0.18, r * 2.0),
            0.38,
            shade,
        );
        self.rect(
            x - r * 0.45,
            x + r * 0.45,
            y_shade - 0.04,
            y_shade + 0.02,
            z - r * 0.45,
            z + r * 0.45,
            glow,
        );
    }

    fn planter_tree(&mut self, x: f32, y0: f32, z: f32, pot_r: f32, h: f32, pot_tint: Tint) {
        let soil = color([0.24, 0.18, 0.13], 1.0);
        let bark = color([0.36, 0.26, 0.18], 1.0);
        let leaf = color([0.24, 0.47, 0.25], 1.0);
        let pot_h = pot_r * 1.42;
        self.mesh.tapered(
            self.base + Vec3::new(x, y0, z),
            Vec3::new(pot_r * 2.0, pot_h, pot_r * 2.0),
            1.16,
            pot_tint,
        );
        self.rect(
            x - pot_r * 0.90,
            x + pot_r * 0.90,
            y0 + pot_h - 0.03,
            y0 + pot_h + 0.01,
            z - pot_r * 0.90,
            z + pot_r * 0.90,
            soil,
        );
        self.mesh.tapered(
            self.base + Vec3::new(x, y0 + pot_h, z),
            Vec3::new(0.09, h * 0.44, 0.09),
            0.56,
            bark,
        );
        let key = (x.to_bits() as u64)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .wrapping_add((z.to_bits() as u64).rotate_left(17));
        super::civic::emit_botanical_shrub(
            self.mesh,
            self.base + Vec3::new(x, y0 + pot_h + h * 0.20, z),
            (pot_r * 1.65).max(0.34),
            (h * 0.72).max(0.52),
            leaf,
            Lod::Mid,
            key,
        );
    }

    fn shade_tree_fallback(
        &mut self,
        x: f32,
        y0: f32,
        z: f32,
        trunk_h: f32,
        crown_r: f32,
        idx: usize,
    ) {
        let bark = color([0.33, 0.24, 0.17], 1.0);
        let leaf = color([0.23, 0.46, 0.24], 1.0);
        self.mesh.tapered(
            self.base + Vec3::new(x, y0, z),
            Vec3::new(0.34, trunk_h, 0.34),
            0.54,
            bark,
        );
        super::civic::emit_botanical_shrub(
            self.mesh,
            self.base + Vec3::new(x, y0 + trunk_h - 0.25, z),
            crown_r,
            crown_r * 1.35,
            leaf,
            Lod::Far,
            0x7111_A000 + idx as u64 * 131,
        );
    }

    fn chair(&mut self, x: f32, y0: f32, z: f32, facing_yaw: f32, wood: Tint, pad: Tint) {
        let rot = Quat::from_rotation_y(facing_yaw);
        let at = |lx: f32, ly: f32, lz: f32| {
            self.base + Vec3::new(x, y0, z) + rot * Vec3::new(lx, ly, lz)
        };
        for &(lx, lz) in &[(-0.17, -0.17), (0.17, -0.17), (-0.17, 0.17), (0.17, 0.17)] {
            self.mesh
                .oriented_box(at(lx, 0.22, lz), Vec3::new(0.045, 0.44, 0.045), rot, wood);
        }
        self.mesh
            .oriented_box(at(0.0, 0.45, 0.0), Vec3::new(0.42, 0.055, 0.42), rot, pad);
        self.mesh
            .oriented_box(at(0.0, 0.69, -0.18), Vec3::new(0.42, 0.42, 0.05), rot, wood);
    }

    fn cutaway_shell(
        &mut self,
        w: f32,
        d: f32,
        h_back: f32,
        h_front: f32,
        wt: f32,
        ext: Tint,
        inner: Tint,
        cap: Tint,
        door_x0: f32,
        door_x1: f32,
    ) {
        let cap_h = 0.06;
        // Full-height north (-Z) and west (-X) backdrop walls for readable isometric diorama framing.
        self.rect(0.0, w, 0.0, h_back, 0.0, wt * 0.5, ext);
        self.rect(wt * 0.5, w - wt * 0.5, 0.0, h_back, wt * 0.5, wt, inner);
        self.rect(0.0, w, h_back, h_back + cap_h, 0.0, wt, cap);

        self.rect(0.0, wt * 0.5, 0.0, h_back, 0.0, d, ext);
        self.rect(wt * 0.5, wt, 0.0, h_back, wt * 0.5, d - wt * 0.5, inner);
        self.rect(0.0, wt, h_back, h_back + cap_h, 0.0, d, cap);

        // Low front south (+Z) and east (+X) cutaway walls so interior vignettes stay unobstructed.
        self.rect(0.0, door_x0, 0.0, h_front, d - wt * 0.5, d, ext);
        self.rect(wt * 0.5, door_x0, 0.0, h_front, d - wt, d - wt * 0.5, inner);
        self.rect(0.0, door_x0, h_front, h_front + cap_h, d - wt, d, cap);

        self.rect(door_x1, w, 0.0, h_front, d - wt * 0.5, d, ext);
        self.rect(
            door_x1,
            w - wt * 0.5,
            0.0,
            h_front,
            d - wt,
            d - wt * 0.5,
            inner,
        );
        self.rect(door_x1, w, h_front, h_front + cap_h, d - wt, d, cap);

        self.rect(w - wt * 0.5, w, 0.0, h_front, 0.0, d, ext);
        self.rect(
            w - wt,
            w - wt * 0.5,
            0.0,
            h_front,
            wt * 0.5,
            d - wt * 0.5,
            inner,
        );
        self.rect(w - wt, w, h_front, h_front + cap_h, 0.0, d, cap);
    }

    fn framed_art_north(&mut self, x0: f32, x1: f32, y0: f32, y1: f32, z: f32, art: Tint) {
        let frame = color([0.26, 0.19, 0.13], 1.0);
        let mat = color([0.94, 0.92, 0.87], 1.0);
        self.rect(x0, x1, y0, y1, z, z + 0.035, frame);
        self.rect(
            x0 + 0.05,
            x1 - 0.05,
            y0 + 0.05,
            y1 - 0.05,
            z + 0.032,
            z + 0.048,
            mat,
        );
        self.rect(
            x0 + 0.13,
            x1 - 0.13,
            y0 + 0.12,
            y1 - 0.12,
            z + 0.045,
            z + 0.058,
            art,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn hipped_roof(
        &mut self,
        x0: f32,
        x1: f32,
        z0: f32,
        z1: f32,
        y_eave: f32,
        y_ridge: f32,
        inset: f32,
        tint: Tint,
        ridge_tint: Tint,
        snow: worldgen::WinterSnowDriftProfile,
    ) {
        let rx0 = (x0 + inset).min((x0 + x1) * 0.5 - 0.1);
        let rx1 = (x1 - inset).max((x0 + x1) * 0.5 + 0.1);
        let rz = (z0 + z1) * 0.5;
        let a = Vec3::new(x0, y_eave, z0);
        let b = Vec3::new(x1, y_eave, z0);
        let c = Vec3::new(x1, y_eave, z1);
        let d = Vec3::new(x0, y_eave, z1);
        let r0 = Vec3::new(rx0, y_ridge, rz);
        let r1 = Vec3::new(rx1, y_ridge, rz);
        let shade_n = [tint[0] * 0.84, tint[1] * 0.85, tint[2] * 0.88, tint[3]];
        let shade_e = [tint[0] * 0.92, tint[1] * 0.92, tint[2] * 0.94, tint[3]];
        // Outward CCW slopes (+Z south, -Z north, +X east, -X west).
        self.quad_ccw([d, c, r1, r0], tint, Surface::Slate);
        self.quad_ccw([b, a, r0, r1], shade_n, Surface::Slate);
        self.quad_ccw([c, b, r1, r1], shade_e, Surface::Slate);
        self.quad_ccw([a, d, r0, r0], shade_e, Surface::Slate);
        if snow.active {
            let cap_h = snow.roof_snow_cap_thickness_m.clamp(0.12, 0.30);
            let snow_tint = color([0.95, 0.97, 1.0], 1.0);
            let lift = Vec3::Y * cap_h;
            let lift_r = Vec3::Y * (cap_h * 1.08);
            self.quad_ccw(
                [d + lift, c + lift, r1 + lift_r, r0 + lift_r],
                snow_tint,
                Surface::Felt,
            );
            self.quad_ccw(
                [b + lift, a + lift, r0 + lift_r, r1 + lift_r],
                snow_tint,
                Surface::Felt,
            );
            self.quad_ccw(
                [c + lift, b + lift, r1 + lift_r, r1 + lift_r],
                snow_tint,
                Surface::Felt,
            );
            self.quad_ccw(
                [a + lift, d + lift, r0 + lift_r, r0 + lift_r],
                snow_tint,
                Surface::Felt,
            );
        }
        // Solid fascia soffit plate so no edge hairline shows underneath.
        self.rect(x0, x1, y_eave - 0.14, y_eave + 0.02, z0, z1, ridge_tint);
        // Ridge coping beam.
        self.rect(
            rx0 - 0.08,
            rx1 + 0.08,
            y_ridge - 0.05,
            y_ridge + 0.10,
            rz - 0.11,
            rz + 0.11,
            ridge_tint,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn gabled_roof(
        &mut self,
        x0: f32,
        x1: f32,
        z0: f32,
        z1: f32,
        y_eave: f32,
        y_ridge: f32,
        tint: Tint,
        gable: Tint,
        trim: Tint,
        snow: worldgen::WinterSnowDriftProfile,
    ) {
        let rz = (z0 + z1) * 0.5;
        let a = Vec3::new(x0, y_eave, z0);
        let b = Vec3::new(x1, y_eave, z0);
        let c = Vec3::new(x1, y_eave, z1);
        let d = Vec3::new(x0, y_eave, z1);
        let r0 = Vec3::new(x0, y_ridge, rz);
        let r1 = Vec3::new(x1, y_ridge, rz);
        let shade_n = [tint[0] * 0.82, tint[1] * 0.83, tint[2] * 0.86, tint[3]];
        self.quad_ccw([d, c, r1, r0], tint, Surface::Slate);
        self.quad_ccw([b, a, r0, r1], shade_n, Surface::Slate);
        if snow.active {
            let cap_h = snow.roof_snow_cap_thickness_m.clamp(0.12, 0.30);
            let snow_tint = color([0.95, 0.97, 1.0], 1.0);
            let lift = Vec3::Y * cap_h;
            let lift_r = Vec3::Y * (cap_h * 1.08);
            self.quad_ccw(
                [d + lift, c + lift, r1 + lift_r, r0 + lift_r],
                snow_tint,
                Surface::Felt,
            );
            self.quad_ccw(
                [b + lift, a + lift, r0 + lift_r, r1 + lift_r],
                snow_tint,
                Surface::Felt,
            );
        }
        // Inset masonry gable end triangles.
        let gx0 = x0 + 0.35;
        let gx1 = x1 - 0.35;
        self.tri_ccw(
            Vec3::new(gx1, y_eave, z1 - 0.28),
            Vec3::new(gx1, y_eave, z0 + 0.28),
            Vec3::new(gx1, y_ridge - 0.05, rz),
            gable,
        );
        self.tri_ccw(
            Vec3::new(gx0, y_eave, z0 + 0.28),
            Vec3::new(gx0, y_eave, z1 - 0.28),
            Vec3::new(gx0, y_ridge - 0.05, rz),
            gable,
        );
        self.rect(x0, x1, y_eave - 0.16, y_eave + 0.02, z0, z1, trim);
        self.rect(
            x0 - 0.06,
            x1 + 0.06,
            y_ridge - 0.04,
            y_ridge + 0.11,
            rz - 0.12,
            rz + 0.12,
            trim,
        );
    }
}

/// Assemble standalone [`BuildingGeometry`] for a Report 16 `v8a` third-place showcase site.
pub(super) fn build_site_geometry(
    world: &Sandbox,
    site: &ThirdPlaceSite,
    coord: ChunkCoord,
) -> BuildingGeometry {
    let mut output = BuildingGeometry::default();
    if site.id.chunk() != coord {
        return output;
    }
    let origin = ground(coord.origin());
    let base = ground(site.min) - origin + Vec3::new(-0.5, FLOOR, -0.5);
    let (wi, di) = site.kind.footprint_m();
    let w = wi as f32;
    let d = di as f32;
    let minute_of_day = world.world_clock().minute_of_day % 1_440;
    let hour = f32::from(minute_of_day) / 60.0;
    let evening = !(6.5..18.5).contains(&hour);

    let snow_seed = (site.id.x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (site.id.y as u64);
    let snow = super::non_grid::evaluate_active_winter_snow(world, 28.0, snow_seed);

    match site.kind {
        ThirdPlaceKind::Cafe => build_cafe(&mut output, base, w, d, evening, snow),
        ThirdPlaceKind::TavernPub => build_tavern(&mut output, base, w, d, evening, snow),
        ThirdPlaceKind::CivicPlaza => {
            build_civic_plaza(
                &mut output.exterior.ground,
                Some(&mut output.exterior_imports),
                base,
                w,
                d,
                evening,
                minute_of_day,
                snow,
                Lod::Near,
            );
            build_civic_plaza(
                &mut output.cutaway,
                None,
                base,
                w,
                d,
                evening,
                minute_of_day,
                snow,
                Lod::Near,
            );
            output.interior_lights.push(work_block::office::Light {
                position: base + Vec3::new(w * 0.5, 4.2, d * 0.5),
                lumens: if evening { 4_600.0 } else { 1_200.0 },
                range: 18.0,
            });
        }
    }
    output
}

/// Emit open-air `ThirdPlaceKind::CivicPlaza` geometry directly into the chunk foundation batch
/// because open-air plazas are deliberately excluded from enclosed `BuildingPlan` lists.
pub(super) fn emit_chunk_open_plazas(
    batch: &mut Batch,
    outdoor_imports: &mut Vec<ImportedFixture>,
    world: &Sandbox,
    region: &worldgen::regional::RegionalWorld,
    coord: ChunkCoord,
    lod: Lod,
) {
    let origin = ground(coord.origin());
    let minute_of_day = world.world_clock().minute_of_day % 1_440;
    let hour = f32::from(minute_of_day) / 60.0;
    let evening = !(6.5..18.5).contains(&hour);
    for site in region.third_places() {
        if !site.kind.is_open_air() || site.min.chunk() != coord {
            continue;
        }
        let snow_seed = (site.id.x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (site.id.y as u64);
        let snow = super::non_grid::evaluate_active_winter_snow(world, 28.0, snow_seed);
        let base = ground(site.min) - origin + Vec3::new(-0.5, FLOOR, -0.5);
        let (wi, di) = site.kind.footprint_m();
        build_civic_plaza(
            batch,
            Some(outdoor_imports),
            base,
            wi as f32,
            di as f32,
            evening,
            minute_of_day,
            snow,
            lod,
        );
    }
}

fn build_cafe(
    output: &mut BuildingGeometry,
    base: Vec3,
    w: f32,
    d: f32,
    evening: bool,
    snow: worldgen::WinterSnowDriftProfile,
) {
    let cream = color([0.92, 0.88, 0.80], 1.0);
    let forest = color([0.16, 0.32, 0.24], 1.0);
    let forest_dark = color([0.11, 0.23, 0.17], 1.0);
    let oak = color([0.74, 0.58, 0.39], 1.0);
    let walnut = color([0.42, 0.29, 0.19], 1.0);
    let marble = color([0.93, 0.91, 0.87], 1.0);
    let stone = color([0.77, 0.75, 0.70], 1.0);
    let patio = color([0.84, 0.81, 0.74], 1.0);
    let slate = color([0.25, 0.28, 0.32], 1.0);
    let terracotta = color([0.72, 0.37, 0.25], 1.0);
    let sage = color([0.39, 0.52, 0.43], 1.0);
    let zellige = color([0.21, 0.45, 0.36], 1.0);
    let brass = color([0.83, 0.68, 0.36], 1.0);
    let iron = color([0.15, 0.16, 0.18], 1.0);
    let poche = color([0.17, 0.18, 0.20], 1.0);
    let glass_tint = color([0.88, 0.92, 0.96], 1.0);
    let warm_votive = color([1.0, 0.78, 0.34], 1.0);
    let espresso = color([0.24, 0.14, 0.09], 1.0);
    let porcelain = color([0.96, 0.95, 0.92], 1.0);
    let h_ext = 3.95_f32;
    let dx0 = w * 0.5 - 0.85;
    let dx1 = w * 0.5 + 0.85;

    // 1. Exterior roofed shell (`output.exterior.ground`).
    {
        let mut eb = Builder {
            mesh: &mut output.exterior.ground,
            base,
        };
        eb.rect(-0.55, w + 0.55, -FLOOR, 0.14, -0.55, d + 2.25, stone);
        eb.up_quad(
            -0.40,
            w + 0.40,
            0.148,
            d - 0.05,
            d + 2.15,
            patio,
            Surface::FrontageBroomConcrete,
        );
        // Main stucco volume + forest-green timber dado band.
        eb.rect(0.0, w, 0.14, h_ext, 0.0, d, cream);
        eb.rect(-0.04, w + 0.04, 0.14, 0.94, -0.04, d + 0.04, forest);
        // Pilasters & frieze fascia signboard along south (+Z) frontage.
        for &px in &[0.08_f32, 3.35, dx0 - 0.12, dx1 + 0.12, 8.65, w - 0.08] {
            eb.rect(
                px - 0.14,
                px + 0.14,
                0.14,
                3.32,
                d - 0.04,
                d + 0.12,
                forest_dark,
            );
        }
        eb.rect(-0.08, w + 0.08, 2.86, 3.44, d - 0.04, d + 0.15, forest_dark);
        eb.rect(2.15, w - 2.15, 2.95, 3.35, d + 0.14, d + 0.19, brass);
        // Real crisp Enamel Cafe Fascia Signboard + Sidewalk A-Frame Menu + Street Corner Nameplate!
        eb.mesh.add_sign(DiegeticSign::new(
            base + Vec3::new(w * 0.5, 3.15, d + 0.21),
            Quat::IDENTITY,
            (w - 4.46).max(4.8),
            0.40,
            SignStyle::EnamelShopfront {
                bg: [22, 46, 34],
                ink: [242, 234, 212],
            },
            [
                "CORNER ROASTERY & PATISSERIE",
                "ETHIOPIAN POUR-OVER $6 | CORTADO $5 | KOUIGN-AMANN $7",
            ],
        ));
        // Sidewalk Chalkboard Menu Board beside front door (`x = dx1 + 1.15, z = d + 0.35`).
        eb.mesh.add_sign(
            DiegeticSign::new(
                base + Vec3::new(dx1 + 1.15, 1.05, d + 0.38),
                Quat::from_rotation_x(-0.18),
                0.82,
                0.96,
                SignStyle::Chalkboard,
                [
                    "FRESH ROAST DAILY",
                    "HONEY BRIOCHE DONUT $9",
                    "UJI MATCHA | YUZU SPRITZ",
                ],
            )
            .double_sided(),
        );
        // Heritage Green Street-Corner Avenue Nameplate mounted on SE corner pilaster!
        eb.mesh.add_sign(DiegeticSign::new(
            base + Vec3::new(w - 1.15, 2.65, d + 0.17),
            Quat::IDENTITY,
            1.65,
            0.34,
            SignStyle::EnamelShopfront {
                bg: [20, 62, 42],
                ink: [248, 246, 238],
            },
            ["MERCER MARKET AVE & ELM ST"],
        ));
        // Cornice lip.
        eb.rect(
            -0.18,
            w + 0.18,
            h_ext - 0.18,
            h_ext + 0.04,
            -0.18,
            d + 0.20,
            cream,
        );
        // South & east parallax café display windows (`Surface::FacadeGlass` reflects sky by day
        // and glows with warm interior depth at golden hour / dusk).
        for &(wx0, wx1) in &[
            (0.34_f32, 3.10),
            (3.58, dx0 - 0.32),
            (dx1 + 0.32, 8.42),
            (8.90, w - 0.34),
        ] {
            eb.rect(wx0, wx1, 0.94, 2.74, d - 0.02, d + 0.055, forest_dark);
            eb.facade_glass_south(wx0, wx1, 0.94, 2.74, d + 0.068, glass_tint);
            let mx = (wx0 + wx1) * 0.5;
            eb.rect(
                mx - 0.04,
                mx + 0.04,
                0.94,
                2.74,
                d + 0.05,
                d + 0.10,
                forest_dark,
            );
            eb.rect(wx0, wx1, 2.18, 2.25, d + 0.05, d + 0.10, forest_dark);
            eb.rect(
                wx0 - 0.04,
                wx1 + 0.04,
                0.89,
                0.95,
                d + 0.03,
                d + 0.12,
                marble,
            );
        }
        for &(wz0, wz1) in &[(1.15_f32, 3.95), (4.65, 7.55)] {
            eb.rect(w - 0.02, w + 0.055, 0.94, 2.74, wz0, wz1, forest_dark);
            eb.facade_glass_east(w + 0.068, 0.94, 2.74, wz0, wz1, glass_tint);
            eb.rect(w + 0.05, w + 0.10, 2.18, 2.25, wz0, wz1, forest_dark);
            eb.rect(
                w - 0.04,
                w + 0.12,
                0.88,
                0.98,
                wz0 - 0.10,
                wz1 + 0.10,
                marble,
            );
        }
        // Double mahogany & parallax-glass entry door centered south, with brass kickplates.
        eb.rect(
            dx0 + 0.06,
            dx1 - 0.06,
            0.14,
            2.52,
            d - 0.02,
            d + 0.08,
            walnut,
        );
        eb.facade_glass_south(
            dx0 + 0.20,
            w * 0.5 - 0.08,
            0.92,
            2.34,
            d + 0.095,
            glass_tint,
        );
        eb.facade_glass_south(
            w * 0.5 + 0.08,
            dx1 - 0.20,
            0.92,
            2.34,
            d + 0.095,
            glass_tint,
        );
        eb.rect(
            dx0 + 0.14,
            w * 0.5 - 0.05,
            0.16,
            0.36,
            d + 0.07,
            d + 0.095,
            brass,
        );
        eb.rect(
            w * 0.5 + 0.05,
            dx1 - 0.14,
            0.16,
            0.36,
            d + 0.07,
            d + 0.095,
            brass,
        );
        eb.rect(
            w * 0.5 - 0.08,
            w * 0.5 - 0.04,
            1.05,
            1.42,
            d + 0.10,
            d + 0.14,
            brass,
        );
        eb.rect(
            w * 0.5 + 0.04,
            w * 0.5 + 0.08,
            1.05,
            1.42,
            d + 0.10,
            d + 0.14,
            brass,
        );
        // Cream & forest-green striped sloped storefront awning + brass support rods.
        let stripes = 18;
        let aw_x0 = 0.20_f32;
        let aw_w = (w - 0.40) / stripes as f32;
        for i in 0..stripes {
            let sx0 = aw_x0 + i as f32 * aw_w;
            let sx1 = sx0 + aw_w;
            let st = if i % 2 == 0 { forest } else { cream };
            eb.quad_ccw(
                [
                    Vec3::new(sx0, 2.28, d + 1.56),
                    Vec3::new(sx1, 2.28, d + 1.56),
                    Vec3::new(sx1, 2.84, d + 0.10),
                    Vec3::new(sx0, 2.84, d + 0.10),
                ],
                st,
                Surface::Concrete,
            );
            eb.rect(sx0, sx1, 2.08, 2.28, d + 1.52, d + 1.57, st);
        }
        for &rx in &[0.32_f32, 3.35, 8.65, w - 0.32] {
            eb.rect(rx - 0.02, rx + 0.02, 2.26, 2.30, d + 0.06, d + 1.54, brass);
            eb.rect(rx - 0.03, rx + 0.03, 2.22, 2.34, d + 0.06, d + 0.13, iron);
        }
        // Sidewalk bistro tables dressed with porcelain espresso cups, brass votive jars & cards.
        for &tx in &[1.95_f32, 3.85, 8.15, 10.05] {
            let tz = d + 1.18;
            eb.rect(tx - 0.22, tx + 0.22, 0.15, 0.19, tz - 0.22, tz + 0.22, iron);
            eb.rect(tx - 0.04, tx + 0.04, 0.18, 0.74, tz - 0.04, tz + 0.04, iron);
            eb.rect(
                tx - 0.40,
                tx + 0.40,
                0.74,
                0.79,
                tz - 0.40,
                tz + 0.40,
                marble,
            );
            // Espresso saucer + cup + crema.
            eb.rect(
                tx - 0.24,
                tx - 0.10,
                0.79,
                0.805,
                tz - 0.15,
                tz - 0.01,
                porcelain,
            );
            eb.rect(
                tx - 0.21,
                tx - 0.13,
                0.805,
                0.865,
                tz - 0.12,
                tz - 0.04,
                porcelain,
            );
            eb.rect(
                tx - 0.20,
                tx - 0.14,
                0.858,
                0.870,
                tz - 0.11,
                tz - 0.05,
                espresso,
            );
            // Tabletop amber brass votive candle jar.
            eb.rect(
                tx - 0.04,
                tx + 0.05,
                0.79,
                0.805,
                tz + 0.02,
                tz + 0.11,
                brass,
            );
            eb.rect(
                tx - 0.03,
                tx + 0.04,
                0.805,
                0.885,
                tz + 0.03,
                tz + 0.10,
                warm_votive,
            );
            eb.rect(
                tx - 0.035,
                tx + 0.045,
                0.885,
                0.90,
                tz + 0.025,
                tz + 0.105,
                iron,
            );
            // Folded menu card & ceramic tumbler.
            eb.rect(
                tx + 0.12,
                tx + 0.25,
                0.79,
                0.802,
                tz - 0.14,
                tz - 0.02,
                cream,
            );
            eb.chair(
                tx - 0.64,
                0.15,
                tz,
                std::f32::consts::FRAC_PI_2,
                forest,
                oak,
            );
            eb.chair(
                tx + 0.64,
                0.15,
                tz,
                -std::f32::consts::FRAC_PI_2,
                forest,
                oak,
            );
        }
        // Walnut-framed sidewalk chalkboard A-frame menu board east of entry door.
        let mx = dx1 + 0.56;
        let mz = d + 1.56;
        eb.rect(
            mx - 0.30,
            mx + 0.30,
            0.15,
            0.96,
            mz - 0.06,
            mz + 0.06,
            walnut,
        );
        eb.rect(
            mx - 0.24,
            mx + 0.24,
            0.26,
            0.88,
            mz + 0.055,
            mz + 0.075,
            iron,
        );
        eb.rect(
            mx - 0.16,
            mx + 0.16,
            0.74,
            0.79,
            mz + 0.072,
            mz + 0.082,
            brass,
        );
        for row in 0..3 {
            let cy = 0.62 - row as f32 * 0.11;
            eb.rect(
                mx - 0.18,
                mx + 0.14 - row as f32 * 0.03,
                cy,
                cy + 0.03,
                mz + 0.072,
                mz + 0.082,
                cream,
            );
        }
        eb.planter_tree(dx0 - 0.42, 0.15, d + 0.46, 0.28, 1.38, terracotta);
        eb.planter_tree(dx1 + 0.42, 0.15, d + 0.46, 0.28, 1.38, terracotta);
        // Hipped charcoal-slate roof + warm brick roaster flue stack.
        eb.hipped_roof(
            -0.48,
            w + 0.48,
            -0.48,
            d + 0.48,
            h_ext,
            h_ext + 2.05,
            2.9,
            slate,
            forest_dark,
            snow,
        );
        eb.rect(
            2.05,
            2.85,
            h_ext + 0.65,
            h_ext + 2.65,
            2.15,
            2.95,
            terracotta,
        );
        eb.rect(1.96, 2.94, h_ext + 2.65, h_ext + 2.80, 2.06, 3.04, stone);
    }

    // 2. Cutaway interior diorama (`output.cutaway` + socket-grounded GLB vignettes).
    {
        let mut ib = Builder {
            mesh: &mut output.cutaway,
            base,
        };
        ib.rect(-0.55, w + 0.55, -FLOOR, 0.01, -0.55, d + 1.85, stone);
        ib.up_quad(
            0.24,
            w - 0.24,
            0.018,
            0.24,
            d - 0.24,
            color([0.87, 0.84, 0.78], 1.0),
            Surface::Terrazzo,
        );
        ib.up_quad(
            0.32,
            3.65,
            0.026,
            3.15,
            d - 0.75,
            color([0.76, 0.63, 0.46], 1.0),
            Surface::UpperBoards,
        );
        ib.cutaway_shell(
            w,
            d,
            3.30,
            0.82,
            0.20,
            cream,
            color([0.94, 0.91, 0.85], 1.0),
            poche,
            dx0,
            dx1,
        );
        // Emerald zellige tile backsplash + chalkboard menu boards + walnut display shelves.
        ib.rect(1.35, 9.65, 0.88, 2.18, 0.27, 0.33, zellige);
        for &(mx0, mx1) in &[(2.10_f32, 4.15), (4.45, 6.50), (6.80, 8.85)] {
            ib.rect(mx0, mx1, 2.28, 3.06, 0.28, 0.34, walnut);
            ib.rect(mx0 + 0.07, mx1 - 0.07, 2.35, 2.99, 0.33, 0.36, iron);
            for row in 0..4 {
                let ry = 2.82 - row as f32 * 0.13;
                ib.rect(
                    mx0 + 0.22,
                    mx1 - 0.28 - (row as f32 * 0.14),
                    ry,
                    ry + 0.035,
                    0.355,
                    0.37,
                    cream,
                );
            }
        }
        ib.rect(1.65, 9.25, 1.56, 1.62, 0.32, 0.60, walnut);
        ib.rect(
            1.65,
            9.25,
            1.53,
            1.56,
            0.35,
            0.44,
            color([1.0, 0.89, 0.64], 1.0),
        );
        // Rear work counter & front fluted-oak espresso + marble pastry counter.
        ib.rect(1.35, 9.65, 0.02, 0.88, 0.30, 0.96, forest);
        ib.rect(1.32, 9.68, 0.88, 0.94, 0.29, 1.00, marble);
        ib.rect(1.55, 9.45, 0.02, 0.92, 2.18, 2.92, oak);
        for slat in 0..38 {
            let sx = 1.66 + slat as f32 * 0.204;
            ib.rect(sx, sx + 0.07, 0.06, 0.90, 2.91, 2.96, walnut);
        }
        ib.rect(1.48, 9.52, 0.92, 0.99, 2.10, 3.00, marble);
        // Brass-framed open-front pastry display vitrine showing golden croissants & tarts.
        for &vx in &[6.55_f32, 8.95] {
            ib.rect(vx - 0.025, vx + 0.025, 0.99, 1.48, 2.18, 2.23, brass);
            ib.rect(vx - 0.025, vx + 0.025, 0.99, 1.48, 2.87, 2.92, brass);
            ib.rect(vx - 0.025, vx + 0.025, 1.45, 1.49, 2.18, 2.92, brass);
        }
        ib.rect(6.55, 8.95, 1.45, 1.49, 2.18, 2.23, brass);
        ib.rect(6.55, 8.95, 1.45, 1.49, 2.87, 2.92, brass);
        ib.up_quad(
            6.57,
            8.93,
            1.485,
            2.20,
            2.90,
            color([0.84, 0.92, 0.94], 0.35),
            Surface::DisplayGlass,
        );
        ib.quad_ccw(
            [
                Vec3::new(6.57, 1.00, 2.91),
                Vec3::new(8.93, 1.00, 2.91),
                Vec3::new(8.93, 1.46, 2.91),
                Vec3::new(6.57, 1.46, 2.91),
            ],
            color([0.84, 0.92, 0.94], 0.30),
            Surface::DisplayGlass,
        );
        ib.rect(6.62, 8.88, 1.22, 1.25, 2.25, 2.86, brass);
        for pi in 0..5 {
            let px = 6.85 + pi as f32 * 0.41;
            ib.rect(
                px - 0.11,
                px + 0.11,
                1.01,
                1.11,
                2.40,
                2.70,
                color([0.83, 0.56, 0.24], 1.0),
            );
            ib.rect(
                px - 0.09,
                px + 0.09,
                1.26,
                1.35,
                2.42,
                2.68,
                if pi % 2 == 0 {
                    terracotta
                } else {
                    color([0.92, 0.77, 0.36], 1.0)
                },
            );
        }
        // West tufted sage-velvet banquette + 3 marble café tables.
        ib.rect(0.30, 1.04, 0.03, 0.46, 3.55, 7.95, sage);
        ib.rect(0.30, 0.48, 0.46, 1.08, 3.55, 7.95, sage);
        for &tz in &[4.35_f32, 5.75, 7.15] {
            ib.rect(1.62, 2.44, 0.72, 0.77, tz - 0.42, tz + 0.42, marble);
            ib.rect(1.98, 2.08, 0.03, 0.72, tz - 0.05, tz + 0.05, iron);
            ib.chair(2.86, 0.03, tz, -std::f32::consts::FRAC_PI_2, walnut, sage);
        }
        // Center-east oak communal trestle table with 6 seats (offset east of central arrival aisle).
        ib.rect(6.95, 10.35, 0.72, 0.79, 4.85, 6.05, oak);
        for &lx in &[7.38_f32, 9.92] {
            ib.rect(lx - 0.08, lx + 0.08, 0.02, 0.72, 5.02, 5.88, walnut);
        }
        for &cx in &[7.52_f32, 8.65, 9.78] {
            ib.chair(cx, 0.02, 4.35, 0.0, walnut, cream);
            ib.chair(cx, 0.02, 6.55, std::f32::consts::PI, walnut, cream);
        }
        // Spun-brass pendants, framed art, and botanical planters.
        for &px in &[2.9, 5.2, 7.5] {
            ib.pendant(px, 2.26, 3.24, 2.55, 0.20, brass);
        }
        ib.pendant(7.95, 2.18, 3.24, 5.45, 0.24, forest);
        ib.pendant(9.35, 2.18, 3.24, 5.45, 0.24, forest);
        ib.framed_art_north(10.0, 11.25, 1.48, 2.42, 0.28, terracotta);
        ib.planter_tree(10.95, 0.02, 1.35, 0.30, 1.62, terracotta);
        ib.planter_tree(10.90, 0.02, 7.70, 0.26, 1.35, marble);
        ib.planter_tree(0.88, 0.02, 1.45, 0.28, 1.48, terracotta);
    }

    let gain = if evening { 1.45 } else { 1.0 };
    output.interior_imports.extend([
        ImportedFixture {
            path: r2_props::COFFEE_MACHINE,
            pose: Transform::from_translation(
                base + Vec3::new(3.15, grounded_prop_y(0.99, r2_props::COFFEE_MACHINE), 2.52),
            ),
        },
        ImportedFixture {
            path: r2_props::MOKA_POT,
            pose: Transform::from_translation(
                base + Vec3::new(3.82, grounded_prop_y(0.99, r2_props::MOKA_POT), 2.56),
            ),
        },
        ImportedFixture {
            path: r2_props::VIGNETTE_PRESERVES_TRAY,
            pose: Transform::from_translation(
                base + Vec3::new(
                    5.15,
                    grounded_prop_y(0.99, r2_props::VIGNETTE_PRESERVES_TRAY),
                    2.54,
                ),
            ),
        },
        ImportedFixture {
            path: r2_props::VIGNETTE_SERVICE_CARAFE,
            pose: Transform::from_translation(
                base + Vec3::new(
                    2.03,
                    grounded_prop_y(0.77, r2_props::VIGNETTE_SERVICE_CARAFE),
                    4.35,
                ),
            ),
        },
        ImportedFixture {
            path: r2_props::VIGNETTE_LIVING_GREENERY,
            pose: Transform::from_translation(
                base + Vec3::new(
                    8.65,
                    grounded_prop_y(0.79, r2_props::VIGNETTE_LIVING_GREENERY),
                    5.45,
                ),
            ),
        },
        ImportedFixture {
            path: r2_props::VIGNETTE_LIVING_READING,
            pose: Transform::from_translation(
                base + Vec3::new(
                    2.03,
                    grounded_prop_y(0.77, r2_props::VIGNETTE_LIVING_READING),
                    7.15,
                ),
            ),
        },
        ImportedFixture {
            path: "kits/models/houseplant-ficus.glb",
            pose: Transform::from_translation(base + Vec3::new(10.95, 0.44, 1.35)),
        },
        ImportedFixture {
            path: "kits/models/houseplant-orange.glb",
            pose: Transform::from_translation(base + Vec3::new(0.88, 0.41, 1.45)),
        },
    ]);
    output.exterior_imports.extend([
        ImportedFixture {
            path: "kits/models/houseplant-ficus.glb",
            pose: Transform::from_translation(base + Vec3::new(dx0 - 0.42, 0.54, d + 0.46)),
        },
        ImportedFixture {
            path: "kits/models/houseplant-orange.glb",
            pose: Transform::from_translation(base + Vec3::new(dx1 + 0.42, 0.54, d + 0.46)),
        },
    ]);
    output.interior_lights.extend([
        work_block::office::Light {
            position: base + Vec3::new(5.2, 2.25, 2.65),
            lumens: 3_400.0 * gain,
            range: 11.5,
        },
        work_block::office::Light {
            position: base + Vec3::new(2.35, 2.15, 5.75),
            lumens: 2_600.0 * gain,
            range: 9.5,
        },
        work_block::office::Light {
            position: base + Vec3::new(7.85, 2.20, 5.45),
            lumens: 3_100.0 * gain,
            range: 11.0,
        },
    ]);
}

fn build_tavern(
    output: &mut BuildingGeometry,
    base: Vec3,
    w: f32,
    d: f32,
    evening: bool,
    snow: worldgen::WinterSnowDriftProfile,
) {
    let brick = color([0.48, 0.24, 0.19], 1.0);
    let mahogany = color([0.24, 0.13, 0.09], 1.0);
    let walnut = color([0.36, 0.22, 0.14], 1.0);
    let oak_floor = color([0.33, 0.22, 0.14], 1.0);
    let olive = color([0.27, 0.33, 0.27], 1.0);
    let oxblood = color([0.47, 0.14, 0.13], 1.0);
    let brass = color([0.85, 0.69, 0.34], 1.0);
    let stone = color([0.52, 0.50, 0.47], 1.0);
    let slate = color([0.20, 0.22, 0.25], 1.0);
    let iron = color([0.13, 0.14, 0.15], 1.0);
    let amber = color([0.98, 0.78, 0.39], 1.0);
    let ember = color([0.96, 0.44, 0.14], 1.0);
    let poche = color([0.17, 0.18, 0.20], 1.0);
    let h_ext = 4.25_f32;
    let dx0 = w * 0.5 - 0.85;
    let dx1 = w * 0.5 + 0.85;

    // 1. Exterior Victorian brick & mahogany pub shell.
    {
        let mut eb = Builder {
            mesh: &mut output.exterior.ground,
            base,
        };
        eb.rect(-0.55, w + 0.55, -FLOOR, 0.20, -0.55, d + 1.55, stone);
        eb.rect(0.0, w, 0.20, h_ext, 0.0, d, brick);
        eb.rect(-0.05, w + 0.05, 0.20, 2.95, d - 0.05, d + 0.08, mahogany);
        eb.rect(w - 0.05, w + 0.08, 0.20, 2.95, -0.05, d + 0.08, mahogany);
        for &px in &[0.12_f32, 3.80, dx0 - 0.10, dx1 + 0.10, 10.20, w - 0.12] {
            eb.rect(
                px - 0.16,
                px + 0.16,
                0.20,
                3.45,
                d - 0.02,
                d + 0.16,
                mahogany,
            );
        }
        // Painted dark timber tavern fascia with gold trim & lantern sconces.
        eb.rect(
            -0.10,
            w + 0.10,
            2.92,
            3.56,
            d - 0.02,
            d + 0.19,
            color([0.14, 0.18, 0.14], 1.0),
        );
        eb.rect(2.55, w - 2.55, 3.01, 3.47, d + 0.18, d + 0.22, brass);
        // Real Illuminated Tavern Fascia Signboard!
        eb.mesh.add_sign(DiegeticSign::new(
            base + Vec3::new(w * 0.5, 3.24, d + 0.24),
            Quat::IDENTITY,
            (w - 5.26).max(5.5),
            0.44,
            SignStyle::IlluminatedCellar,
            [
                "THE OAK & BRASS TAVERN - EST. 1894",
                "BURGER FRONTIER | BARREL-AGED STOUT | ISLAY SINGLE-MALT",
            ],
        ));
        let pub_glass = color([0.92, 0.86, 0.74], 1.0);
        for &(wx0, wx1) in &[
            (0.48_f32, 3.45),
            (4.12, dx0 - 0.34),
            (dx1 + 0.34, 9.88),
            (10.55, w - 0.48),
        ] {
            eb.rect(wx0, wx1, 1.04, 2.66, d + 0.02, d + 0.085, mahogany);
            eb.facade_glass_south(wx0, wx1, 1.04, 2.66, d + 0.10, pub_glass);
            eb.rect(wx0, wx1, 1.56, 1.62, d + 0.09, d + 0.14, brass);
            let mx = (wx0 + wx1) * 0.5;
            eb.rect(
                mx - 0.04,
                mx + 0.04,
                1.04,
                2.66,
                d + 0.09,
                d + 0.13,
                mahogany,
            );
        }
        for &(wz0, wz1) in &[(1.25_f32, 4.25), (5.55, 8.55)] {
            eb.rect(w + 0.02, w + 0.085, 1.04, 2.66, wz0, wz1, mahogany);
            eb.facade_glass_east(w + 0.10, 1.04, 2.66, wz0, wz1, pub_glass);
            eb.rect(w + 0.09, w + 0.14, 1.56, 1.62, wz0, wz1, brass);
        }
        // Entry door + glowing copper sconces + hanging SE bracketed tavern sign.
        eb.rect(
            dx0 + 0.08,
            dx1 - 0.08,
            0.20,
            2.62,
            d + 0.02,
            d + 0.12,
            walnut,
        );
        eb.rect(
            dx0 + 0.28,
            dx1 - 0.28,
            1.48,
            2.40,
            d + 0.09,
            d + 0.14,
            amber,
        );
        for &sx in &[dx0 - 0.24, dx1 + 0.24] {
            eb.rect(sx - 0.10, sx + 0.10, 2.15, 2.44, d + 0.16, d + 0.34, amber);
            eb.rect(sx - 0.13, sx + 0.13, 2.44, 2.54, d + 0.14, d + 0.36, iron);
        }
        eb.rect(w, w + 1.28, 3.24, 3.31, d - 0.22, d - 0.15, iron);
        eb.rect(w + 0.26, w + 1.12, 2.48, 3.16, d - 0.21, d - 0.16, brass);
        // Double-sided hanging tavern blade sign readable from both street approaches!
        eb.mesh.add_sign(
            DiegeticSign::new(
                base + Vec3::new(w + 0.69, 2.82, d - 0.14),
                Quat::IDENTITY,
                0.80,
                0.62,
                SignStyle::IlluminatedCellar,
                ["OAK & BRASS", "ALES & SPIRITS"],
            )
            .double_sided(),
        );
        // Oak planter barrels by entry.
        for &bx in &[dx0 - 0.72, dx1 + 0.72] {
            eb.planter_tree(bx, 0.20, d + 0.56, 0.31, 1.28, walnut);
        }
        // Gabled slate roof + twin brick hearth chimneys.
        eb.gabled_roof(
            -0.52,
            w + 0.52,
            -0.52,
            d + 0.52,
            h_ext,
            h_ext + 2.45,
            slate,
            brick,
            mahogany,
            snow,
        );
        for &cx in &[1.2_f32, w - 2.1] {
            eb.rect(cx, cx + 0.92, h_ext + 0.45, h_ext + 2.95, 4.45, 5.55, brick);
            eb.rect(
                cx - 0.08,
                cx + 1.00,
                h_ext + 2.95,
                h_ext + 3.12,
                4.37,
                5.63,
                stone,
            );
        }
    }

    // 2. Cozy cutaway tavern interior.
    {
        let mut ib = Builder {
            mesh: &mut output.cutaway,
            base,
        };
        ib.rect(-0.55, w + 0.55, -FLOOR, 0.01, -0.55, d + 1.45, stone);
        ib.up_quad(
            0.26,
            w - 0.26,
            0.018,
            0.26,
            d - 0.26,
            oak_floor,
            Surface::UpperBoards,
        );
        // Woven burgundy & ochre runner carpet.
        ib.rect(
            1.95,
            w - 1.95,
            0.022,
            0.036,
            4.25,
            5.55,
            color([0.42, 0.13, 0.12], 1.0),
        );
        ib.rect(
            2.18,
            w - 2.18,
            0.026,
            0.040,
            4.42,
            5.38,
            color([0.62, 0.45, 0.21], 1.0),
        );
        ib.rect(
            2.36,
            w - 2.36,
            0.030,
            0.043,
            4.56,
            5.24,
            color([0.38, 0.12, 0.11], 1.0),
        );
        ib.cutaway_shell(w, d, 3.38, 0.80, 0.20, brick, olive, poche, dx0, dx1);
        // Mahogany wainscoting along north & west interior walls.
        ib.rect(0.29, w - 0.29, 0.02, 1.24, 0.29, 0.37, mahogany);
        ib.rect(0.29, 0.37, 0.02, 1.24, 0.29, d - 0.29, mahogany);
        // Glowing illuminated back-bar walnut dresser & colorful backlit bottles.
        ib.rect(2.15, 10.65, 0.02, 1.12, 0.34, 0.94, mahogany);
        ib.rect(2.15, 10.65, 1.12, 2.86, 0.34, 0.56, mahogany);
        ib.rect(2.15, 2.45, 1.12, 2.86, 0.56, 0.92, mahogany);
        ib.rect(10.35, 10.65, 1.12, 2.86, 0.56, 0.92, mahogany);
        ib.rect(2.10, 10.70, 2.66, 2.92, 0.34, 0.98, mahogany);
        ib.rect(
            2.45,
            10.35,
            1.14,
            2.58,
            0.57,
            0.62,
            color([0.92, 0.74, 0.38], 1.0),
        );
        let bottle_colors = [
            color([0.16, 0.52, 0.24], 1.0),
            color([0.82, 0.46, 0.14], 1.0),
            color([0.72, 0.16, 0.16], 1.0),
            color([0.92, 0.75, 0.28], 1.0),
        ];
        for shelf in 0..3 {
            let sy = 1.24 + shelf as f32 * 0.43;
            ib.rect(2.44, 10.36, sy, sy + 0.05, 0.62, 0.92, walnut);
            for bi in 0..19 {
                let bx = 2.68 + bi as f32 * 0.40;
                let col = bottle_colors[(bi + shelf) % bottle_colors.len()];
                ib.rect(
                    bx - 0.055,
                    bx + 0.055,
                    sy + 0.05,
                    sy + 0.31,
                    0.72,
                    0.83,
                    col,
                );
            }
        }
        // Long sweeping mahogany bar counter with brass footrail & 3 brass draft towers.
        ib.rect(2.05, 10.85, 0.02, 1.02, 2.28, 3.06, mahogany);
        ib.rect(1.96, 10.94, 1.02, 1.10, 2.18, 3.16, walnut);
        ib.rect(2.05, 10.85, 0.16, 0.21, 3.22, 3.28, brass);
        for &tx in &[3.95_f32, 6.45, 8.95] {
            ib.rect(tx - 0.08, tx + 0.08, 1.10, 1.56, 2.58, 2.74, brass);
            ib.rect(tx - 0.24, tx + 0.24, 1.48, 1.57, 2.60, 2.72, brass);
        }
        // 7 oxblood leather & brass barstools.
        for si in 0..7 {
            let sx = 2.65 + si as f32 * 1.26;
            ib.rect(sx - 0.05, sx + 0.05, 0.02, 0.74, 3.58, 3.68, brass);
            ib.rect(sx - 0.20, sx + 0.20, 0.74, 0.82, 3.43, 3.83, oxblood);
        }
        // Side credenza for vintage radio on NE corner.
        ib.rect(11.35, 13.10, 0.02, 0.82, 0.42, 1.08, walnut);
        // West hearthstone fireplace chimney breast with glowing embers.
        ib.rect(0.32, 1.32, 0.02, 3.36, 5.15, 7.65, stone);
        ib.rect(1.08, 1.36, 0.12, 1.18, 5.68, 7.12, iron);
        ib.rect(1.14, 1.38, 0.16, 0.46, 5.88, 6.92, ember);
        ib.rect(1.18, 1.40, 0.36, 0.72, 6.10, 6.70, amber);
        ib.rect(0.32, 1.48, 1.36, 1.50, 4.98, 7.82, mahogany);
        // Three oxblood-leather tufted booths along south & east walls.
        for &(bx0, bx1) in &[(2.35_f32, 5.45), (8.45, 11.55)] {
            let mx = (bx0 + bx1) * 0.5;
            ib.rect(bx0, bx0 + 0.68, 0.02, 0.46, 6.45, 8.75, oxblood);
            ib.rect(bx0, bx0 + 0.24, 0.46, 1.26, 6.45, 8.75, oxblood);
            ib.rect(bx1 - 0.68, bx1, 0.02, 0.46, 6.45, 8.75, oxblood);
            ib.rect(bx1 - 0.24, bx1, 0.46, 1.26, 6.45, 8.75, oxblood);
            ib.rect(mx - 0.56, mx + 0.56, 0.72, 0.79, 6.62, 8.58, walnut);
            ib.rect(mx - 0.08, mx + 0.08, 0.02, 0.72, 7.10, 8.10, iron);
            ib.pendant(mx, 2.08, 3.32, 7.60, 0.24, brass);
        }
        // East booth pair.
        ib.rect(12.28, 13.52, 0.02, 0.46, 2.95, 5.85, oxblood);
        ib.rect(13.26, 13.52, 0.46, 1.22, 2.95, 5.85, oxblood);
        ib.rect(11.15, 12.12, 0.72, 0.79, 3.45, 5.35, walnut);
        ib.rect(11.56, 11.72, 0.02, 0.72, 3.95, 4.85, iron);
        ib.chair(
            10.62,
            0.02,
            3.95,
            std::f32::consts::FRAC_PI_2,
            mahogany,
            oxblood,
        );
        ib.chair(
            10.62,
            0.02,
            4.85,
            std::f32::consts::FRAC_PI_2,
            mahogany,
            oxblood,
        );
        for &px in &[3.5, 6.4, 9.3] {
            ib.pendant(px, 2.24, 3.32, 2.68, 0.22, brass);
        }
        ib.framed_art_north(11.45, 12.95, 1.56, 2.48, 0.30, oxblood);
    }

    let gain = if evening { 1.65 } else { 1.15 };
    output.exterior_imports.extend([
        ImportedFixture {
            path: "kits/models/houseplant-ficus.glb",
            pose: Transform::from_translation(base + Vec3::new(dx0 - 0.72, 0.62, d + 0.56)),
        },
        ImportedFixture {
            path: "kits/models/houseplant-orange.glb",
            pose: Transform::from_translation(base + Vec3::new(dx1 + 0.72, 0.62, d + 0.56)),
        },
    ]);
    output.interior_imports.extend([
        ImportedFixture {
            path: r2_props::RADIO_FIXTURE,
            pose: Transform::from_translation(
                base + Vec3::new(12.22, grounded_prop_y(0.82, r2_props::RADIO_FIXTURE), 0.75),
            ),
        },
        // West-South 4-Course Seated Dining Table (`x = 3.90, y = 0.792, z = 7.60`):
        ImportedFixture {
            path: "kits/models/dining_copper_soup_tureen.glb",
            pose: Transform::from_translation(base + Vec3::new(3.90, 0.792, 7.60)),
        },
        ImportedFixture {
            path: "kits/models/dining_carafe_and_teacups.glb",
            pose: Transform::from_translation(base + Vec3::new(3.90, 0.792, 7.04)),
        },
        ImportedFixture {
            path: "kits/models/dining_porcelain_place_setting.glb",
            pose: Transform::from_translation(base + Vec3::new(3.56, 0.792, 7.24))
                .with_rotation(Quat::from_rotation_y(FRAC_PI_2)),
        },
        ImportedFixture {
            path: "kits/models/dining_porcelain_place_setting.glb",
            pose: Transform::from_translation(base + Vec3::new(3.56, 0.792, 7.98))
                .with_rotation(Quat::from_rotation_y(FRAC_PI_2)),
        },
        ImportedFixture {
            path: "kits/models/dining_porcelain_place_setting.glb",
            pose: Transform::from_translation(base + Vec3::new(4.24, 0.792, 7.24))
                .with_rotation(Quat::from_rotation_y(-FRAC_PI_2)),
        },
        ImportedFixture {
            path: "kits/models/dining_porcelain_place_setting.glb",
            pose: Transform::from_translation(base + Vec3::new(4.24, 0.792, 7.98))
                .with_rotation(Quat::from_rotation_y(-FRAC_PI_2)),
        },
        // East-South Booth Dining Table (`x = 10.00, y = 0.792, z = 7.60`):
        ImportedFixture {
            path: "kits/models/dining_artisan_pastry_stand.glb",
            pose: Transform::from_translation(base + Vec3::new(10.00, 0.792, 7.56)),
        },
        ImportedFixture {
            path: "kits/models/dining_carafe_and_teacups.glb",
            pose: Transform::from_translation(base + Vec3::new(10.00, 0.792, 8.12)),
        },
        ImportedFixture {
            path: "kits/models/dining_porcelain_place_setting.glb",
            pose: Transform::from_translation(base + Vec3::new(9.66, 0.792, 7.36))
                .with_rotation(Quat::from_rotation_y(FRAC_PI_2)),
        },
        ImportedFixture {
            path: "kits/models/dining_porcelain_place_setting.glb",
            pose: Transform::from_translation(base + Vec3::new(10.34, 0.792, 7.36))
                .with_rotation(Quat::from_rotation_y(-FRAC_PI_2)),
        },
        // East Dining Table (`x = 11.63, y = 0.792, z = 4.40`):
        ImportedFixture {
            path: "kits/models/dining_carafe_and_teacups.glb",
            pose: Transform::from_translation(base + Vec3::new(11.78, 0.792, 4.40)),
        },
        ImportedFixture {
            path: "kits/models/dining_porcelain_place_setting.glb",
            pose: Transform::from_translation(base + Vec3::new(11.36, 0.792, 3.95))
                .with_rotation(Quat::from_rotation_y(FRAC_PI_2)),
        },
        ImportedFixture {
            path: "kits/models/dining_porcelain_place_setting.glb",
            pose: Transform::from_translation(base + Vec3::new(11.36, 0.792, 4.85))
                .with_rotation(Quat::from_rotation_y(FRAC_PI_2)),
        },
    ]);
    output.interior_lights.extend([
        work_block::office::Light {
            position: base + Vec3::new(6.45, 2.25, 2.55),
            lumens: 3_600.0 * gain,
            range: 12.0,
        },
        work_block::office::Light {
            position: base + Vec3::new(1.85, 1.35, 6.40),
            lumens: 3_400.0 * gain,
            range: 10.5,
        },
        work_block::office::Light {
            position: base + Vec3::new(3.90, 1.98, 7.60),
            lumens: 3_800.0 * gain,
            range: 9.5,
        },
        work_block::office::Light {
            position: base + Vec3::new(10.00, 1.98, 7.60),
            lumens: 3_500.0 * gain,
            range: 9.5,
        },
    ]);
}

/// Architectural dimensions & island coordinates for the `CivicPlaza` reflecting water basin,
/// shared by [`build_civic_plaza`] and unit tests to guarantee zero walkway intrusion.
#[derive(Clone, Copy, Debug)]
struct ReflectingBasinLayout {
    rim_mid_apothem: f32,
    water_apothem: f32,
    bed_y: f32,
    water_y: f32,
    coping_top_y: f32,
    islands: [([f32; 2], f32, f32); 2],
    weir_offset: [f32; 2],
}

const CIVIC_BASIN_LAYOUT: ReflectingBasinLayout = ReflectingBasinLayout {
    // Strictly inside `plaza_elevation.rs` non-walkable octagon (`r_apothem = 2.947 m`, `r_lip = 3.09 m`).
    rim_mid_apothem: 2.74,
    water_apothem: 2.60,
    // Cleanly above `CivicPlazaFlagstones2K` (`y = 0.202`) so the dark slate basin bed never Z-fights.
    bed_y: 0.226,
    water_y: 0.455,
    coping_top_y: 0.510,
    // Two asymmetrical circular dark-rimmed tree-island planters rising out of the water (`[dx, dz], r, y_top`).
    islands: [([-0.90, -0.62], 0.84, 0.575), ([0.96, 0.66], 0.66, 0.555)],
    // Minimalist bronze architectural spillway weir on the NE basin quadrant.
    weir_offset: [0.92, -0.88],
};

/// Number of low architectural blackened-steel path bollards framing a `CivicPlaza`.
pub(super) const CIVIC_PLAZA_BOLLARD_COUNT: usize = 16;

/// Shared `(local_x, local_z, base_y, total_h)` placements for the 16 low architectural
/// blackened-steel courtyard path bollards (4 on the reflecting basin diagonal corners +
/// 8 flanking the 4 wide cardinal entrance parapet ends + 4 outer promenade corners).
/// Every anchor sits strictly inside a `walkable == false` zone in `plaza_elevation.rs`.
pub(super) fn civic_plaza_bollard_anchors(
    w: f32,
    d: f32,
) -> [(f32, f32, f32, f32); CIVIC_PLAZA_BOLLARD_COUNT] {
    let cx = w * 0.5;
    let cz = d * 0.5;
    // `r = 2.94 m < FOUNTAIN_COPING_LIP_RADIUS_M (3.09 m)` -> strictly inside basin coping rim.
    let diag = 2.94 * std::f32::consts::FRAC_1_SQRT_2;
    [
        // 4 Reflecting basin diagonal corner bollards (amber glow reflects directly in the water).
        (cx - diag, cz - diag, 0.210, 0.74),
        (cx + diag, cz - diag, 0.210, 0.74),
        (cx - diag, cz + diag, 0.210, 0.74),
        (cx + diag, cz + diag, 0.210, 0.74),
        // 8 Cardinal entrance parapet-end bollards (keeping full 5.10 m entrances 100% open).
        (5.32, 0.14, 0.210, 0.76),
        (w - 5.32, 0.14, 0.210, 0.76),
        (5.32, d - 0.14, 0.210, 0.76),
        (w - 5.32, d - 0.14, 0.210, 0.76),
        (0.14, 5.32, 0.210, 0.76),
        (0.14, d - 5.32, 0.210, 0.76),
        (w - 0.14, 5.32, 0.210, 0.76),
        (w - 0.14, d - 5.32, 0.210, 0.76),
        // 4 Outer promenade corner bollards anchoring the perimeter planter troughs.
        (0.14, 0.14, 0.210, 0.76),
        (w - 0.14, 0.14, 0.210, 0.76),
        (0.14, d - 0.14, 0.210, 0.76),
        (w - 0.14, d - 0.14, 0.210, 0.76),
    ]
}

/// Shared `(local_x, local_z, diffuser_y0, diffuser_y1)` anchors for the 4 classic globe lamps
/// so `outdoors.rs` can attach live `view_assets.lamp_bulb` emissive cores with zero new materials.
pub(super) fn civic_plaza_globe_lamp_anchors(w: f32, d: f32) -> [(f32, f32, f32, f32); 4] {
    [
        (4.85, 4.85, 3.27, 3.61),
        (w - 4.85, 4.85, 3.27, 3.61),
        (4.85, d - 4.85, 3.27, 3.61),
        (w - 4.85, d - 4.85, 3.27, 3.61),
    ]
}

#[allow(clippy::too_many_arguments)]
fn build_civic_plaza(
    mesh: &mut Batch,
    mut imports: Option<&mut Vec<ImportedFixture>>,
    base: Vec3,
    w: f32,
    d: f32,
    evening: bool,
    minute_of_day: u16,
    snow: worldgen::WinterSnowDriftProfile,
    lod: Lod,
) {
    use super::civic::{
        BloomPalette, BlossomTreeMode, IvyClimbMode, emit_blossom_canopy_tree,
        emit_climbing_ivy_vines, emit_fallen_leaf_scatter, emit_hydrangea_cluster,
        emit_ornamental_grass_tuft,
    };

    let ivy_autumn_shift = if snow.active { 0.65_f32 } else { 0.35_f32 };

    let mut pb = Builder { mesh, base };
    let limestone = color([0.88, 0.85, 0.78], 1.0);
    let limestone_warm = color([0.83, 0.79, 0.71], 1.0);
    let curb = color([0.72, 0.69, 0.63], 1.0);
    let terracotta = color([0.75, 0.52, 0.40], 1.0);
    let terracotta_alt = color([0.67, 0.45, 0.34], 1.0);
    let cedar = color([0.72, 0.48, 0.27], 1.0);
    let cedar_dark = color([0.60, 0.38, 0.21], 1.0);
    let steel = color([0.14, 0.16, 0.19], 1.0);
    let steel_rim = color([0.28, 0.31, 0.36], 1.0);
    let bronze = color([0.42, 0.34, 0.21], 1.0);
    let bronze_deep = color([0.28, 0.22, 0.14], 1.0);
    let brass_bright = color([0.86, 0.71, 0.37], 1.0);
    let basin_bed = color([0.07, 0.09, 0.11], 1.0);
    let basin_grid = color([0.11, 0.13, 0.16], 1.0);
    let basalt_joint = color([0.22, 0.23, 0.25], 1.0);
    // Neutral mineral tint lets `Surface::PoolWater` (`water.wesl`) drive Snell Beer-Lambert
    // absorption, dual-scroll capillary ripples, caustics, and mirror Fresnel sky reflections.
    let water = color([0.88, 0.94, 0.97], 0.92);
    let spray = color([0.86, 0.93, 0.97], 0.72);
    let soil = color([0.21, 0.16, 0.11], 1.0);
    // Calibrated for `Surface::CutTurf` dark-green albedo (~linear 0.13, 0.17, 0.06) so island
    // & planter sedge collars read as lush rich emerald grass rather than black spikes.
    let sedge_deep = color([0.48, 0.74, 0.42], 1.0);
    let sedge_bright = color([0.68, 0.92, 0.54], 1.0);
    let globe = if evening {
        color([1.0, 0.88, 0.52], 1.0)
    } else {
        color([0.99, 0.94, 0.78], 1.0)
    };
    let bollard_amber = if evening {
        color([1.0, 0.82, 0.36], 1.0)
    } else {
        color([1.0, 0.88, 0.52], 1.0)
    };
    let pergola_glow = if evening {
        color([1.0, 0.84, 0.46], 1.0)
    } else {
        color([0.99, 0.89, 0.60], 1.0)
    };
    let cx = w * 0.5;
    let cz = d * 0.5;
    let basin = CIVIC_BASIN_LAYOUT;

    // 1. Subdivided terrain-conforming limestone plinth & wet-puddle compatible base deck
    //    (`1.0 m` cells so `chunk.rs` drapes every vertex conformally into concave hillsides with
    //    ZERO drumhead bridging across the central reflecting basin or pedestrian shins!).
    let point_inside_basin = |px: f32, pz: f32, apothem: f32| -> bool {
        const OCT_COS: f32 = 0.923_879_5;
        const OCT_SIN: f32 = 0.382_683_4;
        let adx = (px - cx).abs();
        let adz = (pz - cz).abs();
        adx.max(adz) * OCT_COS + adx.min(adz) * OCT_SIN < apothem
    };
    let grid_n = 16usize;
    let x_min = -0.18_f32;
    let x_max = w + 0.18;
    let z_min = -0.18_f32;
    let z_max = d + 0.18;
    let cell_w = (x_max - x_min) / grid_n as f32;
    let cell_d = (z_max - z_min) / grid_n as f32;
    for iz in 0..grid_n {
        let za = z_min + iz as f32 * cell_d;
        let zb = za + cell_d;
        for ix in 0..grid_n {
            let xa = x_min + ix as f32 * cell_w;
            let xb = xa + cell_w;
            let mx = 0.5 * (xa + xb);
            let mz = 0.5 * (za + zb);
            // Omit base deck cells strictly inside the reflecting basin so the deck can never
            // bridge or Z-fight over the dark slate floor (`0.226`) or `PoolWater` (`0.455`).
            if point_inside_basin(mx, mz, basin.water_apothem - 0.08)
                && point_inside_basin(xa, za, basin.rim_mid_apothem)
                && point_inside_basin(xb, zb, basin.rim_mid_apothem)
            {
                continue;
            }
            pb.up_quad(xa, xb, 0.184, za, zb, limestone, Surface::ParkSetts);
        }
    }
    // Subdivided perimeter plinth step & curb skirt framing all 4 edges (`16` segments/side).
    let outer_x0 = -0.55_f32;
    let outer_x1 = w + 0.55;
    let outer_z0 = -0.55_f32;
    let outer_z1 = d + 0.55;
    for seg in 0..grid_n {
        let t0 = seg as f32 / grid_n as f32;
        let t1 = (seg + 1) as f32 / grid_n as f32;
        let sx0 = outer_x0 + (outer_x1 - outer_x0) * t0;
        let sx1 = outer_x0 + (outer_x1 - outer_x0) * t1;
        let sz0 = outer_z0 + (outer_z1 - outer_z0) * t0;
        let sz1 = outer_z0 + (outer_z1 - outer_z0) * t1;
        let smx = 0.5 * (sx0 + sx1);
        let smz = 0.5 * (sz0 + sz1);
        let sw = (sx1 - sx0) + 0.01;
        let sd = (sz1 - sz0) + 0.01;
        // Lower stepped limestone curb ledge (`-FLOOR..0.10`) along North, South, West, East edges.
        pb.mesh.surface_box(
            base + Vec3::new(smx, (0.10 - FLOOR) * 0.5, -0.365),
            Vec3::new(sw, 0.10 + FLOOR, 0.39),
            curb,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_box(
            base + Vec3::new(smx, (0.10 - FLOOR) * 0.5, d + 0.365),
            Vec3::new(sw, 0.10 + FLOOR, 0.39),
            curb,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_box(
            base + Vec3::new(-0.365, (0.10 - FLOOR) * 0.5, smz),
            Vec3::new(0.39, 0.10 + FLOOR, sd),
            curb,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_box(
            base + Vec3::new(w + 0.365, (0.10 - FLOOR) * 0.5, smz),
            Vec3::new(0.39, 0.10 + FLOOR, sd),
            curb,
            Surface::TowerDressedStone,
        );
        // Upper paver riser step (`0.10..0.184`) along all 4 perimeter edges.
        let ux0 = x_min + (x_max - x_min) * t0;
        let ux1 = x_min + (x_max - x_min) * t1;
        let uz0 = z_min + (z_max - z_min) * t0;
        let uz1 = z_min + (z_max - z_min) * t1;
        let umx = 0.5 * (ux0 + ux1);
        let umz = 0.5 * (uz0 + uz1);
        pb.mesh.surface_box(
            base + Vec3::new(umx, 0.142, z_min + 0.09),
            Vec3::new((ux1 - ux0) + 0.01, 0.084, 0.22),
            limestone_warm,
            Surface::ParkSetts,
        );
        pb.mesh.surface_box(
            base + Vec3::new(umx, 0.142, z_max - 0.09),
            Vec3::new((ux1 - ux0) + 0.01, 0.084, 0.22),
            limestone_warm,
            Surface::ParkSetts,
        );
        pb.mesh.surface_box(
            base + Vec3::new(x_min + 0.09, 0.142, umz),
            Vec3::new(0.22, 0.084, (uz1 - uz0) + 0.01),
            limestone_warm,
            Surface::ParkSetts,
        );
        pb.mesh.surface_box(
            base + Vec3::new(x_max - 0.09, 0.142, umz),
            Vec3::new(0.22, 0.084, (uz1 - uz0) + 0.01),
            limestone_warm,
            Surface::ParkSetts,
        );
    }

    // 2. High-frequency flush walkable promenade border bands & kerb edging stones
    //    positioned cleanly at `y = 0.208..0.211` above `CivicPlazaFlagstones2K` (`y = 0.202`)
    //    with mathematically disjoint footprints (ZERO overlapping/coplanar faces!).
    // 2a. Central octagonal promenade apron partitioned into 4 strictly disjoint concentric
    //     masonry rings + 8 clean radial basalt expansion joints sharing exact boundary vertices
    //     (subdivided 4 segments/side so per-vertex DEM draping stays 100% watertight & Z-fight free!).
    const COS_PI_8: f32 = 0.923_879_5;
    const APRON_JOINT_HALF_W: f32 = 0.016;
    const APRON_SUB_SEGS: usize = 4;
    let s_trim = APRON_JOINT_HALF_W / COS_PI_8;
    let oct_corners = |apothem: f32, y: f32| -> [Vec3; 8] {
        let r = apothem / COS_PI_8;
        std::array::from_fn(|k| {
            let a = (k as f32) * TAU / 8.0;
            base + Vec3::new(cx + a.sin() * r, y, cz + a.cos() * r)
        })
    };
    let unit_corners = oct_corners(1.0, 0.0);
    let side_tangents: [Vec3; 8] = std::array::from_fn(|k| {
        let n = (k + 1) % 8;
        let d = unit_corners[n] - unit_corners[k];
        Vec3::new(d.x, 0.0, d.z).normalize()
    });
    // Disjoint concentric apothem bands:
    //   Ring 0: Inner pale-limestone kerb collar    [2.870, 3.040] at y = 0.211 (ParkSetts)
    //   Ring 1: Inner pale-limestone apron ring     [3.040, 3.230] at y = 0.209 (Terrazzo)
    //   Ring 2: Inset terracotta clay-sett ring     [3.230, 3.490] at y = 0.2085 (CornerClaySetts)
    //   Ring 3: Outer pale-limestone border ring    [3.490, 3.740] at y = 0.209 (Terrazzo)
    let apron_rings: [(f32, f32, f32, Surface, bool); 4] = [
        (2.870, 3.040, 0.2110, Surface::ParkSetts, false),
        (3.040, 3.230, 0.2090, Surface::Terrazzo, false),
        (3.230, 3.490, 0.2085, Surface::CornerClaySetts, true),
        (3.490, 3.740, 0.2090, Surface::Terrazzo, false),
    ];
    for (ring_idx, &(a_in, a_out, y, surf, is_terracotta)) in apron_rings.iter().enumerate() {
        let v_in = oct_corners(a_in, y);
        let v_out = oct_corners(a_out, y);
        let y_joint = y - 0.0005;
        let j_in = oct_corners(a_in, y_joint);
        let j_out = oct_corners(a_out, y_joint);

        for k in 0..8 {
            let n = (k + 1) % 8;
            let prev = (k + 7) % 8;
            let tk = side_tangents[k];
            let t_prev = side_tangents[prev];

            // Trimmed masonry trapezoid along side `k` strictly between corner joints `k` and `n`.
            let in_s = v_in[k] + tk * s_trim;
            let in_e = v_in[n] - tk * s_trim;
            let out_s = v_out[k] + tk * s_trim;
            let out_e = v_out[n] - tk * s_trim;
            for seg in 0..APRON_SUB_SEGS {
                let u0 = seg as f32 / APRON_SUB_SEGS as f32;
                let u1 = (seg + 1) as f32 / APRON_SUB_SEGS as f32;
                let p_in0 = in_s.lerp(in_e, u0);
                let p_in1 = in_s.lerp(in_e, u1);
                let p_out0 = out_s.lerp(out_e, u0);
                let p_out1 = out_s.lerp(out_e, u1);
                let tint = if is_terracotta {
                    if (k + seg).is_multiple_of(2) {
                        terracotta
                    } else {
                        terracotta_alt
                    }
                } else if ring_idx == 0 {
                    limestone
                } else if ring_idx == 3 && (k + seg).is_multiple_of(3) {
                    limestone_warm
                } else {
                    limestone
                };
                pb.mesh
                    .surface_face([p_in0, p_out0, p_out1, p_in1], tint, surf);
                // Crisp vertical step riser at inner kerb edge & outer perimeter down to flagstones.
                if ring_idx == 0 {
                    let drop = Vec3::Y * (0.2090 - y);
                    pb.mesh.surface_face(
                        [p_out0 + drop, p_out1 + drop, p_out1, p_out0],
                        limestone_warm,
                        Surface::ParkSetts,
                    );
                } else if ring_idx == 3 {
                    let drop = Vec3::Y * (0.2020 - y);
                    pb.mesh.surface_face(
                        [p_out0 + drop, p_out1 + drop, p_out1, p_out0],
                        curb,
                        Surface::ParkSetts,
                    );
                }
            }

            // Disjoint radial basalt expansion joint strip centered on corner ray `k` for this ring.
            let jl_in = j_in[k] - t_prev * s_trim;
            let jl_out = j_out[k] - t_prev * s_trim;
            let jr_in = j_in[k] + tk * s_trim;
            let jr_out = j_out[k] + tk * s_trim;
            pb.mesh.surface_face(
                [jl_in, jl_out, jr_out, jr_in],
                basalt_joint,
                Surface::ParkSetts,
            );
        }
    }
    // 2b. Staggered warm terracotta & limestone promenade runner bands flanking all 4 cardinal axes
    //     (cleanly `+6..8 mm` proud of `CivicPlazaFlagstones2K` at `y = 0.202`, disjoint from apron).
    let emit_paver_runner =
        |pb: &mut Builder<'_>, x0: f32, z0: f32, len: f32, along_z: bool, seed_idx: usize| {
            let steps = (len / 0.56).floor().max(1.0) as usize;
            let step = len / steps as f32;
            for k in 0..steps {
                let t0 = k as f32 * step;
                let t1 = t0 + step - 0.025;
                let warm_c = if (k + seed_idx).is_multiple_of(2) {
                    terracotta
                } else {
                    terracotta_alt
                };
                let kerb_c = if (k + seed_idx).is_multiple_of(3) {
                    limestone_warm
                } else {
                    limestone
                };
                if along_z {
                    pb.up_quad(
                        x0 + 0.12,
                        x0 + 0.44,
                        0.208,
                        z0 + t0,
                        z0 + t1,
                        warm_c,
                        Surface::CornerClaySetts,
                    );
                    pb.up_quad(
                        x0,
                        x0 + 0.105,
                        0.210,
                        z0 + t0,
                        z0 + t1,
                        kerb_c,
                        Surface::ParkSetts,
                    );
                    pb.up_quad(
                        x0 + 0.455,
                        x0 + 0.56,
                        0.210,
                        z0 + t0,
                        z0 + t1,
                        kerb_c,
                        Surface::ParkSetts,
                    );
                } else {
                    pb.up_quad(
                        x0 + t0,
                        x0 + t1,
                        0.208,
                        z0 + 0.12,
                        z0 + 0.44,
                        warm_c,
                        Surface::CornerClaySetts,
                    );
                    pb.up_quad(
                        x0 + t0,
                        x0 + t1,
                        0.210,
                        z0,
                        z0 + 0.105,
                        kerb_c,
                        Surface::ParkSetts,
                    );
                    pb.up_quad(
                        x0 + t0,
                        x0 + t1,
                        0.210,
                        z0 + 0.455,
                        z0 + 0.56,
                        kerb_c,
                        Surface::ParkSetts,
                    );
                }
            }
        };
    for (ri, &rx) in [5.52_f32, 9.92_f32].iter().enumerate() {
        emit_paver_runner(&mut pb, rx, 0.34, 4.02, true, ri);
        emit_paver_runner(&mut pb, rx, 11.64, 4.02, true, ri + 2);
    }
    for (ri, &rz) in [5.52_f32, 9.92_f32].iter().enumerate() {
        emit_paver_runner(&mut pb, 0.34, rz, 4.02, false, ri + 4);
        emit_paver_runner(&mut pb, 11.64, rz, 4.02, false, ri + 6);
    }
    // 2c. Outer perimeter staggered kerb border stones framing the wet flagstone quadrants
    //     (North/South span full corner `[0.24..5.44]`, West/East trimmed to `[0.60..5.44]` so
    //     all 4 corners stay strictly disjoint with zero coplanar overlap at `y = 0.209`!).
    for (ei, &(s0, s1)) in [(0.24_f32, 5.44_f32), (10.56_f32, w - 0.24)]
        .iter()
        .enumerate()
    {
        let span = s1 - s0;
        let segs = (span / 0.62).floor().max(1.0) as usize;
        let step = span / segs as f32;
        for k in 0..segs {
            let a0 = s0 + k as f32 * step;
            let a1 = a0 + step - 0.022;
            let c_st = if (k + ei).is_multiple_of(2) {
                limestone
            } else {
                limestone_warm
            };
            pb.up_quad(a0, a1, 0.209, 0.24, 0.58, c_st, Surface::ParkSetts);
            pb.up_quad(a0, a1, 0.209, d - 0.58, d - 0.24, c_st, Surface::ParkSetts);
        }
    }
    for (ei, &(s0, s1)) in [(0.60_f32, 5.44_f32), (10.56_f32, d - 0.60)]
        .iter()
        .enumerate()
    {
        let span = s1 - s0;
        let segs = (span / 0.62).floor().max(1.0) as usize;
        let step = span / segs as f32;
        for k in 0..segs {
            let a0 = s0 + k as f32 * step;
            let a1 = a0 + step - 0.022;
            let c_st = if (k + ei).is_multiple_of(2) {
                limestone
            } else {
                limestone_warm
            };
            pb.up_quad(0.24, 0.58, 0.209, a0, a1, c_st, Surface::ParkSetts);
            pb.up_quad(w - 0.58, w - 0.24, 0.209, a0, a1, c_st, Surface::ParkSetts);
        }
    }

    // 3. Architectural Dark-Rimmed Reflecting Water Basin & Circular Tree-Island Planters
    //    (Danis Ziyakaev *Green Microdistrict / LINDEN* signature water courtyard motif).
    let contact_ao = color([0.055, 0.060, 0.070], 1.0);
    let wet_stone = color([0.045, 0.052, 0.062], 1.0);
    let damp_stone = color([0.082, 0.092, 0.108], 1.0);
    let coping_crown = color([0.35, 0.38, 0.43], 1.0);
    let r_mid = basin.rim_mid_apothem;
    // Recessed outer contact AO toe-kick plinth skirt anchoring the basin wall onto the kerb collar.
    pb.octagonal_mitered_ring_prism(
        cx,
        cz,
        r_mid + 0.125,
        r_mid + 0.155,
        0.211,
        0.236,
        contact_ao,
        Surface::TowerDressedStone,
        true,
        false,
    );
    // Main mitered dark charcoal-slate architectural basin wall (`y = 0.211..0.474`).
    pb.octagonal_mitered_ring_prism(
        cx,
        cz,
        r_mid - 0.125,
        r_mid + 0.125,
        0.211,
        0.474,
        steel,
        Surface::TowerDressedStone,
        false,
        false,
    );
    // Inner `0.18 m` capillary wet-stone darkening collar hugging the inner octagonal basin wall
    // across & cleanly above `basin.water_y = 0.455` (proud by 12 mm so zero Z-fighting!).
    pb.octagonal_mitered_ring_prism(
        cx,
        cz,
        r_mid - 0.137,
        r_mid - 0.125,
        0.294,
        basin.water_y + 0.011,
        wet_stone,
        Surface::TowerDressedStone,
        false,
        false,
    );
    pb.octagonal_mitered_ring_prism(
        cx,
        cz,
        r_mid - 0.136,
        r_mid - 0.125,
        basin.water_y + 0.011,
        0.474,
        damp_stone,
        Surface::TowerDressedStone,
        true,
        false,
    );
    // Crisp dark recessed under-coping drip-kerf shadow reveal (`y = 0.474..0.484`).
    pb.octagonal_mitered_ring_prism(
        cx,
        cz,
        r_mid - 0.145,
        r_mid + 0.145,
        0.474,
        0.484,
        contact_ao,
        Surface::TowerDressedStone,
        false,
        true,
    );
    // Stepped overhanging brushed-graphite coping slab (`y = 0.484..0.500`, clean mitered corners).
    pb.octagonal_mitered_ring_prism(
        cx,
        cz,
        r_mid - 0.175,
        r_mid + 0.175,
        0.484,
        0.500,
        steel_rim,
        Surface::TowerDressedStone,
        false,
        true,
    );
    // Chamfered upper coping bevel crown (`y = 0.500..0.510 = basin.coping_top_y`) catching sky light.
    pb.octagonal_chamfered_coping_crown(
        cx,
        cz,
        r_mid - 0.175,
        r_mid + 0.175,
        r_mid - 0.153,
        r_mid + 0.153,
        0.500,
        basin.coping_top_y,
        coping_crown,
        steel_rim,
        Surface::TowerDressedStone,
    );
    // Deep dark slate-stone reflecting basin floor (`y = 0.226`) + subtle submerged ashlar grid.
    pb.octagonal_up_disc(
        cx,
        cz,
        basin.bed_y,
        basin.water_apothem,
        basin_bed,
        Surface::TowerDressedStone,
    );
    for g in [-1.50_f32, -0.50, 0.50, 1.50] {
        for seg in 0..4 {
            let s0 = -2.30 + seg as f32 * 1.15;
            let s1 = s0 + 1.15;
            pb.up_quad(
                cx + s0,
                cx + s1,
                basin.bed_y + 0.005,
                cz + g - 0.025,
                cz + g + 0.025,
                basin_grid,
                Surface::TowerDressedStone,
            );
            pb.up_quad(
                cx + g - 0.025,
                cx + g + 0.025,
                basin.bed_y + 0.005,
                cz + s0,
                cz + s1,
                basin_grid,
                Surface::TowerDressedStone,
            );
        }
    }
    // Expansive calm mirror-like `Surface::PoolWater` sheet (`y = 0.455`, 22.9 cm optical depth).
    pb.octagonal_up_disc(
        cx,
        cz,
        basin.water_y,
        basin.water_apothem + 0.02,
        water,
        Surface::PoolWater,
    );

    // 3b. Two Circular Dark-Rimmed Tree-Island Planters Rising Directly Out of the Water Basin!
    for (island_idx, &([idx_x, idx_z], island_r, island_top_y)) in basin.islands.iter().enumerate()
    {
        let ix = cx + idx_x;
        let iz = cz + idx_z;
        pb.circular_dark_planter_drum(
            ix,
            iz,
            island_r,
            basin.bed_y,
            basin.water_y,
            island_top_y,
            steel,
            steel_rim,
            soil,
        );
        // Dense emerald ornamental sedge / fountain-grass collar spilling right up to the dark steel rim.
        let tuft_n = if lod == Lod::Near { 10 } else { 6 };
        for t in 0..tuft_n {
            let a = t as f32 * (TAU / tuft_n as f32) + island_idx as f32 * 0.65;
            let tr = island_r * 0.62;
            emit_ornamental_grass_tuft(
                pb.mesh,
                base + Vec3::new(ix + a.cos() * tr, island_top_y - 0.012, iz + a.sin() * tr),
                0.28,
                0.35 + (t % 3) as f32 * 0.04,
                if t % 2 == 0 { sedge_deep } else { sedge_bright },
                lod,
                0x151A_0000 + island_idx as u64 * 97 + t as u64 * 17,
            );
        }
        // Center ornamental grass base + graceful slender multi-stemmed island tree canopy!
        emit_ornamental_grass_tuft(
            pb.mesh,
            base + Vec3::new(ix, island_top_y - 0.012, iz),
            0.32,
            0.38,
            sedge_deep,
            lod,
            0x151A_BEEF + island_idx as u64 * 31,
        );
        if island_idx == 0 {
            // Hero NW Island: graceful slender multi-stemmed sunlit linden arching over the water.
            emit_blossom_canopy_tree(
                pb.mesh,
                base + Vec3::new(ix, island_top_y - 0.02, iz),
                1.88,
                1.48,
                BlossomTreeMode::LindenCanopy,
                lod,
                0xC1F1_7001,
            );
            // Multi-height periwinkle, violet & cream-blush hydrangea pockets tucked around the trunk.
            if lod != Lod::Far {
                for (hi, &(ox, oz, rad, ht, pal)) in [
                    (
                        0.36_f32,
                        0.30_f32,
                        0.32_f32,
                        0.42_f32,
                        BloomPalette::HydrangeaBlue,
                    ),
                    (-0.18, 0.44, 0.30, 0.38, BloomPalette::BlushBlossom),
                    (-0.42, 0.14, 0.28, 0.35, BloomPalette::HydrangeaViolet),
                ]
                .iter()
                .enumerate()
                {
                    emit_hydrangea_cluster(
                        pb.mesh,
                        base + Vec3::new(ix + ox, island_top_y - 0.01, iz + oz),
                        rad,
                        ht,
                        pal,
                        lod,
                        0xC1F1_8001 + hi as u64 * 19,
                    );
                }
            }
        } else {
            // Accent SE Island: lush soft-pink ornamental cherry/magnolia + vivid hydrangea collar!
            emit_blossom_canopy_tree(
                pb.mesh,
                base + Vec3::new(ix, island_top_y - 0.02, iz),
                1.50,
                1.18,
                BlossomTreeMode::PinkCherry,
                lod,
                0xC1F1_7002,
            );
            if lod != Lod::Far {
                for (hi, &(ox, oz, rad, ht, pal)) in [
                    (
                        -0.26_f32,
                        0.22_f32,
                        0.30_f32,
                        0.40_f32,
                        BloomPalette::HydrangeaBlue,
                    ),
                    (0.24, 0.24, 0.28, 0.36, BloomPalette::HydrangeaViolet),
                    (-0.04, -0.30, 0.27, 0.33, BloomPalette::BlushBlossom),
                ]
                .iter()
                .enumerate()
                {
                    emit_hydrangea_cluster(
                        pb.mesh,
                        base + Vec3::new(ix + ox, island_top_y - 0.01, iz + oz),
                        rad,
                        ht,
                        pal,
                        lod,
                        0xC1F1_8002 + hi as u64 * 23,
                    );
                }
            }
        }
        // Floating golden/copper fallen leaves drifting gently on the calm water around each drum!
        if !snow.active && lod != Lod::Far {
            emit_fallen_leaf_scatter(
                pb.mesh,
                base + Vec3::new(ix, basin.water_y + 0.005, iz),
                island_r + 0.60,
                island_r + 0.56,
                if lod == Lod::Near { 22 } else { 9 },
                true,
                Surface::ClinicalPlaster,
                0xF10A_7000 + island_idx as u64 * 73,
            );
        }
    }

    // 3c. Sculpted Dark-Bronze Architectural Spillway Water Weir (NE basin quadrant):
    //     stepped bronze water blade with burnished-brass lip & translucent laminar water sheet.
    let wx = cx + basin.weir_offset[0];
    let wz = cz + basin.weir_offset[1];
    pb.mesh.surface_box(
        base + Vec3::new(wx, 0.42, wz),
        Vec3::new(0.56, 0.38, 0.42),
        steel,
        Surface::TowerDressedStone,
    );
    pb.mesh.surface_box(
        base + Vec3::new(wx + 0.03, 0.68, wz),
        Vec3::new(0.46, 0.30, 0.34),
        bronze_deep,
        Surface::TowerDressedStone,
    );
    pb.mesh.surface_box(
        base + Vec3::new(wx + 0.02, 0.845, wz),
        Vec3::new(0.52, 0.034, 0.40),
        bronze,
        Surface::TowerDressedStone,
    );
    pb.mesh.surface_box(
        base + Vec3::new(wx - 0.25, 0.805, wz),
        Vec3::new(0.18, 0.024, 0.28),
        brass_bright,
        Surface::TowerDressedStone,
    );
    // Translucent laminar water veil & concentric surface shimmer disc.
    pb.mesh.surface_box(
        base + Vec3::new(wx - 0.33, 0.625, wz),
        Vec3::new(0.032, 0.35, 0.24),
        spray,
        Surface::Water,
    );
    pb.circular_up_disc_16(
        wx - 0.37,
        wz,
        basin.water_y + 0.006,
        0.36,
        spray,
        Surface::PoolWater,
    );

    // 4. Perimeter Massed Blue-Violet, Periwinkle, Cream-Blush Hydrangea & Lavender Border Planters
    //    (strictly within the 8 non-walkable perimeter parapet spans, keeping all 4 cardinal
    //    entrances `5.45..10.55` 100% open & unobstructed!).
    let emit_perimeter_hydrangea_border =
        |pb: &mut Builder<'_>, start: f32, end: f32, fixed: f32, along_x: bool, edge_idx: usize| {
            let mid = 0.5 * (start + end);
            let span = (end - start).abs();
            // Lower warm-limestone kerb + dark charcoal-steel trough rim (`y = 0.18..0.44`).
            let (base_c, base_sz, rim_sz, rail_pos, rail_sz) = if along_x {
                (
                    Vec3::new(mid, 0.25, fixed),
                    Vec3::new(span, 0.14, 0.36),
                    Vec3::new(span + 0.02, 0.13, 0.38),
                    Vec3::new(mid, 0.72, fixed),
                    Vec3::new(span - 0.12, 0.028, 0.028),
                )
            } else {
                (
                    Vec3::new(fixed, 0.25, mid),
                    Vec3::new(0.36, 0.14, span),
                    Vec3::new(0.38, 0.13, span + 0.02),
                    Vec3::new(fixed, 0.72, mid),
                    Vec3::new(0.028, 0.028, span - 0.12),
                )
            };
            pb.mesh
                .surface_box(base + base_c, base_sz, curb, Surface::ParkSetts);
            pb.mesh.surface_box(
                base + Vec3::new(base_c.x, 0.385, base_c.z),
                rim_sz,
                steel,
                Surface::TowerDressedStone,
            );
            // Rich mulch bed strip inside the trough rim.
            if along_x {
                pb.up_quad(
                    start + 0.08,
                    end - 0.08,
                    0.445,
                    fixed - 0.14,
                    fixed + 0.14,
                    soil,
                    Surface::GardenMulch,
                );
            } else {
                pb.up_quad(
                    fixed - 0.14,
                    fixed + 0.14,
                    0.445,
                    start + 0.08,
                    end - 0.08,
                    soil,
                    Surface::GardenMulch,
                );
            }
            // Delicate blackened-steel architectural garden rail framing the massed hydrangeas.
            pb.mesh.surface_box(
                base + rail_pos,
                rail_sz,
                steel_rim,
                Surface::TowerDressedStone,
            );
            let post_n = ((span / 0.92).round() as usize).max(2);
            for pi in 0..=post_n {
                let t = start + 0.10 + (span - 0.20) * (pi as f32 / post_n as f32);
                let p_at = if along_x {
                    Vec3::new(t, 0.58, fixed)
                } else {
                    Vec3::new(fixed, 0.58, t)
                };
                pb.mesh.surface_box(
                    base + p_at,
                    Vec3::new(0.030, 0.29, 0.030),
                    steel,
                    Surface::TowerDressedStone,
                );
            }
            // Dense cascading multi-height hydrangea, cream-blush & lavender ribbon!
            let clump_n = if lod == Lod::Far { 5 } else { 9 };
            for ci in 0..clump_n {
                let frac = (ci as f32 + 0.5) / clump_n as f32;
                let t = start + 0.30 + (span - 0.60) * frac;
                let c_pos = if along_x {
                    Vec3::new(t, 0.43, fixed)
                } else {
                    Vec3::new(fixed, 0.43, t)
                };
                let palette = match (ci + edge_idx) % 5 {
                    0 | 2 => BloomPalette::HydrangeaBlue,
                    1 => BloomPalette::HydrangeaViolet,
                    3 => BloomPalette::BlushBlossom,
                    _ => BloomPalette::Lavender,
                };
                // Multi-height botanical rhythm: extra lush behind the cedar benches (`t ~ 3..5.2`).
                let tier_h = 0.52 + [0.00_f32, 0.11, 0.05, 0.16, 0.08][ci % 5];
                emit_hydrangea_cluster(
                    pb.mesh,
                    base + c_pos,
                    0.46,
                    tier_h,
                    palette,
                    lod,
                    0xB04D_0000 + edge_idx as u64 * 137 + ci as u64 * 29,
                );
            }
        };
    for (si, &(sx0, sx1)) in [(-0.14_f32, 5.42_f32), (10.58_f32, w + 0.14)]
        .iter()
        .enumerate()
    {
        emit_perimeter_hydrangea_border(&mut pb, sx0, sx1, 0.04, true, si * 2);
        emit_perimeter_hydrangea_border(&mut pb, sx0, sx1, d - 0.04, true, si * 2 + 1);
    }
    for (si, &(sz0, sz1)) in [(-0.14_f32, 5.42_f32), (10.58_f32, d + 0.14)]
        .iter()
        .enumerate()
    {
        emit_perimeter_hydrangea_border(&mut pb, sz0, sz1, 0.04, false, 4 + si * 2);
        emit_perimeter_hydrangea_border(&mut pb, sz0, sz1, w - 0.04, false, 4 + si * 2 + 1);
    }

    // 5. 4 Corner Raised Architectural Seat-Planters (`±1.38 m`) with Slatted Cedar Benches,
    //    Massed Blue-Violet Hydrangea Understory, Ornamental Grasses & Corner Shade Trees.
    for (idx, &(px, pz)) in [
        (2.75_f32, 2.75),
        (w - 2.75, 2.75),
        (2.75, d - 2.75),
        (w - 2.75, d - 2.75),
    ]
    .iter()
    .enumerate()
    {
        // Disjoint flush limestone collar border strips around each corner planter (`y = 0.208`).
        pb.up_quad(
            px - 1.50,
            px + 1.50,
            0.208,
            pz - 1.50,
            pz - 1.29,
            limestone_warm,
            Surface::ParkSetts,
        );
        pb.up_quad(
            px - 1.50,
            px + 1.50,
            0.208,
            pz + 1.29,
            pz + 1.50,
            limestone_warm,
            Surface::ParkSetts,
        );
        pb.up_quad(
            px - 1.50,
            px - 1.29,
            0.208,
            pz - 1.29,
            pz + 1.29,
            limestone_warm,
            Surface::ParkSetts,
        );
        pb.up_quad(
            px + 1.29,
            px + 1.50,
            0.208,
            pz - 1.29,
            pz + 1.29,
            limestone_warm,
            Surface::ParkSetts,
        );
        // Dark recessed contact AO shadow skirt + dark shadow plinth + warm-limestone ashlar body.
        pb.mesh.surface_box(
            base + Vec3::new(px, 0.219, pz),
            Vec3::new(2.64, 0.022, 2.64),
            contact_ao,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_box(
            base + Vec3::new(px, 0.260, pz),
            Vec3::new(2.58, 0.060, 2.58),
            steel,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_box(
            base + Vec3::new(px, 0.435, pz),
            Vec3::new(2.64, 0.30, 2.64),
            limestone,
            Surface::ParkSetts,
        );
        pb.mesh.surface_box(
            base + Vec3::new(px, 0.605, pz),
            Vec3::new(2.70, 0.045, 2.70),
            steel_rim,
            Surface::TowerDressedStone,
        );
        pb.up_quad(
            px - 1.18,
            px + 1.18,
            0.625,
            pz - 1.18,
            pz + 1.18,
            soil,
            Surface::GardenMulch,
        );
        // Crafted 4-slat warm cedar perimeter seating ledges on North & South planter sides
        // (strictly inside `±1.38 m`!).
        for &side_sign in &[-1.0_f32, 1.0_f32] {
            let ledge_z0 = pz + side_sign * 1.06;
            for slat in 0..4 {
                let sz = ledge_z0 + side_sign * (slat as f32 * 0.082 + 0.032);
                let s_tint = if slat % 2 == 0 { cedar } else { cedar_dark };
                pb.mesh.surface_box(
                    base + Vec3::new(px, 0.652, sz),
                    Vec3::new(2.72, 0.042, 0.064),
                    s_tint,
                    Surface::Oak,
                );
            }
            for &br_x in &[-1.04_f32, 0.0, 1.04] {
                pb.mesh.surface_box(
                    base + Vec3::new(px + br_x, 0.618, pz + side_sign * 1.20),
                    Vec3::new(0.055, 0.042, 0.30),
                    steel,
                    Surface::TowerDressedStone,
                );
            }
        }
        // Dense multi-height blue-violet, periwinkle & cream-blush hydrangea masses flanking the cedar benches!
        for (ci, &(ox, oz, h_add)) in [
            (-0.68_f32, -0.58_f32, 0.02_f32),
            (0.68, -0.58, 0.10),
            (-0.68, 0.58, 0.08),
            (0.68, 0.58, 0.00),
            (0.0, -0.66, 0.14),
            (0.0, 0.66, 0.12),
        ]
        .iter()
        .enumerate()
        {
            let pal = match (idx + ci) % 5 {
                0 | 2 => BloomPalette::HydrangeaBlue,
                1 => BloomPalette::HydrangeaViolet,
                3 => BloomPalette::BlushBlossom,
                _ => BloomPalette::Lavender,
            };
            emit_hydrangea_cluster(
                pb.mesh,
                base + Vec3::new(px + ox, 0.615, pz + oz),
                0.46,
                0.56 + h_add,
                pal,
                lod,
                0xC04E_0000 + idx as u64 * 173 + ci as u64 * 37,
            );
        }
        for (gi, &(ox, oz)) in [
            (-0.76_f32, 0.0_f32),
            (0.76, 0.0),
            (-0.42, -0.70),
            (0.42, 0.70),
        ]
        .iter()
        .enumerate()
        {
            emit_ornamental_grass_tuft(
                pb.mesh,
                base + Vec3::new(px + ox, 0.615, pz + oz),
                0.30,
                0.38,
                if gi % 2 == 0 {
                    sedge_deep
                } else {
                    sedge_bright
                },
                lod,
                0xC04E_A000 + idx as u64 * 89 + gi as u64 * 19,
            );
        }
        // Keep imported `PLAZA_LINDEN_TREE_PATH` shade trees (preserving ArchViz Bayer sightline dither)
        // AND pair the northern background corner planters with a soft pink blossom accent bough!
        if lod != Lod::Far {
            if let Some(out_imports) = imports.as_deref_mut() {
                let yaw = (idx as f32) * 1.48 + 0.35;
                let sc = 0.94 + (idx % 3) as f32 * 0.04;
                out_imports.push(ImportedFixture {
                    path: PLAZA_LINDEN_TREE_PATH,
                    pose: Transform::from_translation(base + Vec3::new(px, 0.625, pz))
                        .with_rotation(Quat::from_rotation_y(yaw))
                        .with_scale(Vec3::splat(sc)),
                });
            }
            if idx < 2 && lod == Lod::Near {
                let shift_x = if idx == 0 { 0.42 } else { -0.42 };
                emit_blossom_canopy_tree(
                    pb.mesh,
                    base + Vec3::new(px + shift_x, 0.62, pz - 0.34),
                    1.75,
                    1.05,
                    BlossomTreeMode::PinkCherry,
                    lod,
                    0xB105_5000 + idx as u64 * 53,
                );
            }
        } else {
            pb.shade_tree_fallback(px, 0.62, pz, 2.35, 1.72, idx);
        }
        // Procedural climbing ivy hugging the courtyard-facing stone retaining wall of each corner
        // seat-planter (East face on west planters, West face on east planters — clear of cedar
        // seating on N/S sides, clear of cardinal walkways, and >1.1 m clear of the octagonal apron).
        if lod != Lod::Far {
            let is_west_planter = idx % 2 == 0;
            let face_x = if is_west_planter {
                px + 1.32
            } else {
                px - 1.32
            };
            let outward = if is_west_planter {
                Vec3::X
            } else {
                Vec3::NEG_X
            };
            emit_climbing_ivy_vines(
                pb.mesh,
                base + Vec3::new(face_x, 0.25, pz),
                IvyClimbMode::WallFace {
                    outward,
                    width: 1.72,
                    height: 0.36,
                },
                3,
                ivy_autumn_shift,
                lod,
                0x1F40_5000 + idx as u64 * 79,
            );
        }
        // Seasonal fallen autumn/summer leaf drift around the corner planter kerbs (`y = 0.213`).
        if !snow.active && lod != Lod::Far {
            emit_fallen_leaf_scatter(
                pb.mesh,
                base + Vec3::new(px, 0.213, pz),
                2.25,
                2.25,
                if lod == Lod::Near { 16 } else { 7 },
                false,
                Surface::ClinicalPlaster,
                0x1EAF_C000 + idx as u64 * 101,
            );
        }
    }

    // 6. 2 Architectural Slatted Cedar & Blackened-Steel Courtyard Benches
    //    (strictly within `(cx - 3.9, 1.45)` and `(cx + 3.9, d - 1.45)`, `±1.26 × ±0.35 m`).
    for (bi, &(bx, bz, back_sign)) in [
        (cx - 3.9, 1.45_f32, -1.0_f32),
        (cx + 3.9, d - 1.45, 1.0_f32),
    ]
    .iter()
    .enumerate()
    {
        // Cantilevered blackened-steel U-frames (3 legs with recessed contact AO skirts & footplates).
        for &lx in &[-1.02_f32, 0.0, 1.02] {
            pb.mesh.surface_box(
                base + Vec3::new(bx + lx, 0.208, bz),
                Vec3::new(0.146, 0.010, 0.66),
                contact_ao,
                Surface::TowerDressedStone,
            );
            pb.mesh.surface_box(
                base + Vec3::new(bx + lx, 0.223, bz),
                Vec3::new(0.11, 0.020, 0.62),
                steel,
                Surface::TowerDressedStone,
            );
            pb.mesh.surface_box(
                base + Vec3::new(bx + lx, 0.335, bz - 0.24),
                Vec3::new(0.065, 0.24, 0.065),
                steel,
                Surface::TowerDressedStone,
            );
            pb.mesh.surface_box(
                base + Vec3::new(bx + lx, 0.335, bz + 0.24),
                Vec3::new(0.065, 0.24, 0.065),
                steel,
                Surface::TowerDressedStone,
            );
            pb.mesh.surface_box(
                base + Vec3::new(bx + lx, 0.445, bz),
                Vec3::new(0.068, 0.042, 0.58),
                steel_rim,
                Surface::TowerDressedStone,
            );
            // Sloped backrest steel spine.
            pb.mesh.surface_oriented_box(
                base + Vec3::new(bx + lx, 0.635, bz + back_sign * 0.265),
                Vec3::new(0.052, 0.38, 0.048),
                Quat::from_rotation_x(-back_sign * 0.18),
                steel,
                Surface::TowerDressedStone,
            );
        }
        // 5 individual warm cedar timber seat slats with crisp shadow gaps.
        for s in 0..5 {
            let sz = bz - 0.22 + s as f32 * 0.11;
            pb.mesh.surface_box(
                base + Vec3::new(bx, 0.486, sz),
                Vec3::new(2.48, 0.044, 0.084),
                if (s + bi) % 2 == 0 { cedar } else { cedar_dark },
                Surface::Oak,
            );
        }
        // 3 contoured slatted cedar backrest rails.
        for r in 0..3 {
            let ry = 0.58 + r as f32 * 0.105;
            let rz = bz + back_sign * (0.245 + r as f32 * 0.018);
            pb.mesh.surface_oriented_box(
                base + Vec3::new(bx, ry, rz),
                Vec3::new(2.48, 0.078, 0.036),
                Quat::from_rotation_x(-back_sign * 0.18),
                if r % 2 == 0 { cedar } else { cedar_dark },
                Surface::Oak,
            );
        }
    }

    // 7. Warm-Lit Architectural North Pergola Arbor (posts strictly at existing coordinates,
    //    headroom >= 2.82 m, 15 crisp cedar louver beams + warm cove glow strips!).
    for &(px, pz) in &[
        (5.63_f32, 0.93_f32),
        (10.37, 0.93),
        (5.63, 2.53),
        (10.37, 2.53),
    ] {
        // Recessed dark contact AO plinth skirt + stepped cast-bronze base shoe + steel column.
        pb.mesh.surface_box(
            base + Vec3::new(px, 0.217, pz),
            Vec3::new(0.29, 0.016, 0.29),
            contact_ao,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_box(
            base + Vec3::new(px, 0.290, pz),
            Vec3::new(0.24, 0.130, 0.24),
            bronze,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_box(
            base + Vec3::new(px, 1.60, pz),
            Vec3::new(0.16, 2.66, 0.16),
            steel,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_box(
            base + Vec3::new(px, 2.91, pz),
            Vec3::new(0.22, 0.08, 0.22),
            bronze,
            Surface::TowerDressedStone,
        );
    }
    // Steel perimeter fascia header beams (open central skylight bay for crisp louver shadows).
    for &hz in &[0.93_f32, 2.53_f32] {
        pb.mesh.surface_box(
            base + Vec3::new(cx, 2.98, hz),
            Vec3::new(5.16, 0.16, 0.18),
            steel,
            Surface::TowerDressedStone,
        );
        // Warm recessed linear architectural cove light bar beneath each header beam!
        pb.mesh.surface_box(
            base + Vec3::new(cx, 2.885, hz),
            Vec3::new(4.42, 0.036, 0.075),
            pergola_glow,
            Surface::ClinicalPlaster,
        );
    }
    for &hx in &[5.63_f32, 10.37_f32] {
        pb.mesh.surface_box(
            base + Vec3::new(hx, 2.98, 1.73),
            Vec3::new(0.18, 0.16, 1.90),
            steel,
            Surface::TowerDressedStone,
        );
    }
    // 15 crisp warm cedar louver rafters overhead (`Surface::Oak`, rhythmic sunlit shadow slats!).
    for bi in 0..15 {
        let sx = 5.64 + bi as f32 * 0.337;
        pb.mesh.surface_box(
            base + Vec3::new(sx, 3.12, 1.73),
            Vec3::new(0.085, 0.14, 2.24),
            if bi % 2 == 0 { cedar } else { cedar_dark },
            Surface::Oak,
        );
    }
    // Subtle climbing flowering vine accents + procedural ForestTools-inspired climbing ivy
    // ascending the 4 north pergola columns, trailing across the fascia lintel beams, and hugging
    // select north perimeter stone planter retaining edges (strictly keeping all 4 cardinal
    // entrances, promenade walkways, crowd spots, and octagonal apron rings 100% unobstructed!).
    if lod != Lod::Far {
        for (vi, &vx) in [5.52_f32, 10.48_f32].iter().enumerate() {
            emit_hydrangea_cluster(
                pb.mesh,
                base + Vec3::new(vx, 0.42, 0.78),
                0.28,
                0.42,
                BloomPalette::Lavender,
                lod,
                0x9E46_0000 + vi as u64 * 41,
            );
        }
        // 4 North Pergola columns: meandering GroundedBark vine stems + layered emerald/autumn ivy.
        for (pi, &(px, pz)) in [
            (5.63_f32, 0.93_f32),
            (10.37, 0.93),
            (5.63, 2.53),
            (10.37, 2.53),
        ]
        .iter()
        .enumerate()
        {
            emit_climbing_ivy_vines(
                pb.mesh,
                base + Vec3::new(px, 0.36, pz),
                IvyClimbMode::Column {
                    radius: 0.092,
                    height: 2.50,
                },
                if pi >= 2 { 3 } else { 2 },
                ivy_autumn_shift,
                lod,
                0x1F40_7000 + pi as u64 * 97,
            );
        }
        // North Pergola lintel beams: front south-facing fascia (prominently framed in Plate B & C),
        // rear north fascia, and east/west side beams (all vertices >= 2.65 m headroom!).
        emit_climbing_ivy_vines(
            pb.mesh,
            base + Vec3::new(5.63, 2.98, 2.53),
            IvyClimbMode::LintelBeam {
                span: Vec3::new(4.74, 0.0, 0.0),
                outward: Vec3::Z,
                half_thickness: 0.095,
            },
            3,
            ivy_autumn_shift,
            lod,
            0x1F40_7101,
        );
        emit_climbing_ivy_vines(
            pb.mesh,
            base + Vec3::new(5.63, 2.98, 0.93),
            IvyClimbMode::LintelBeam {
                span: Vec3::new(4.74, 0.0, 0.0),
                outward: Vec3::NEG_Z,
                half_thickness: 0.095,
            },
            2,
            ivy_autumn_shift,
            lod,
            0x1F40_7102,
        );
        for (si, &(sx, out_x)) in [(5.63_f32, -1.0_f32), (10.37, 1.0)].iter().enumerate() {
            emit_climbing_ivy_vines(
                pb.mesh,
                base + Vec3::new(sx, 2.98, 0.93),
                IvyClimbMode::LintelBeam {
                    span: Vec3::new(0.0, 0.0, 1.60),
                    outward: Vec3::new(out_x, 0.0, 0.0),
                    half_thickness: 0.095,
                },
                2,
                ivy_autumn_shift,
                lod,
                0x1F40_7110 + si as u64 * 31,
            );
        }
        // Select north perimeter stone planter retaining edges framing the north courtyard backdrop
        // (strictly outside `[5.45..10.55]` cardinal entrances!).
        for (ri, &rx) in [2.75_f32, w - 2.75].iter().enumerate() {
            emit_climbing_ivy_vines(
                pb.mesh,
                base + Vec3::new(rx, 0.23, 0.23),
                IvyClimbMode::WallFace {
                    outward: Vec3::Z,
                    width: 2.00,
                    height: 0.25,
                },
                3,
                ivy_autumn_shift,
                lod,
                0x1F40_7200 + ri as u64 * 53,
            );
        }
    }

    // 8. 4 Classic Black Cast-Iron Architectural Globe Lamps around the reflecting basin apron
    //    + 16 Low Blackened-Steel Courtyard Path Bollards with Warm Amber Recessed Diffuser Bands!
    for &(lx, lz, _, _) in &civic_plaza_globe_lamp_anchors(w, d) {
        // Recessed dark contact AO skirt + stepped cast-iron plinth pad grounding the lamp post.
        pb.mesh.surface_box(
            base + Vec3::new(lx, 0.216, lz),
            Vec3::new(0.38, 0.016, 0.38),
            contact_ao,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_box(
            base + Vec3::new(lx, 0.236, lz),
            Vec3::new(0.35, 0.024, 0.35),
            steel,
            Surface::TowerDressedStone,
        );
        pb.surface_tapered(
            base + Vec3::new(lx, 0.248, lz),
            Vec3::new(0.32, 0.472, 0.32),
            0.52,
            steel,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_box(
            base + Vec3::new(lx, 0.74, lz),
            Vec3::new(0.18, 0.055, 0.18),
            bronze,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_box(
            base + Vec3::new(lx, 1.99, lz),
            Vec3::new(0.105, 2.48, 0.105),
            steel,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_box(
            base + Vec3::new(lx, 3.24, lz),
            Vec3::new(0.24, 0.06, 0.24),
            bronze,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_box(
            base + Vec3::new(lx, 3.44, lz),
            Vec3::new(0.38, 0.36, 0.38),
            globe,
            Surface::ClinicalPlaster,
        );
        pb.surface_tapered(
            base + Vec3::new(lx, 3.62, lz),
            Vec3::new(0.36, 0.12, 0.36),
            0.22,
            steel_rim,
            Surface::TowerDressedStone,
        );
    }
    if lod != Lod::Far {
        for (bi, &(bx, bz, by0, bh)) in civic_plaza_bollard_anchors(w, d).iter().enumerate() {
            // First 4 bollards sit on the elevated diagonal reflecting-basin coping rim.
            let coping_collar_y = (bi < 4).then_some(basin.coping_top_y);
            pb.courtyard_path_bollard(
                bx,
                bz,
                by0,
                bh,
                coping_collar_y,
                steel,
                steel_rim,
                bronze,
                bollard_amber,
            );
        }
    }

    // 9. Refined Bronze-and-Limestone Civic Wayfinding Clock Stele (`(13.65, 5.65)`, strictly
    //    within existing `±0.74 × ±0.46 m` envelope, keeping `DiegeticSign` exact!).
    let clx = 13.65_f32;
    let clz = cz - 2.35;
    let dial_ivory = color([0.98, 0.96, 0.90], 1.0);
    // Recessed dark contact AO plinth skirt + stepped dark-bronze plinth + bright limestone base
    // (`Surface::ParkSetts` avoids lower-wall dirt-skirt muddying so the monument reads luminous!).
    pb.mesh.surface_oriented_box(
        base + Vec3::new(clx, 0.213, clz),
        Vec3::new(1.46, 0.018, 0.90),
        Quat::IDENTITY,
        contact_ao,
        Surface::TowerDressedStone,
    );
    pb.mesh.surface_oriented_box(
        base + Vec3::new(clx, 0.297, clz),
        Vec3::new(1.40, 0.150, 0.84),
        Quat::IDENTITY,
        steel,
        Surface::TowerDressedStone,
    );
    pb.mesh.surface_oriented_box(
        base + Vec3::new(clx, 0.48, clz),
        Vec3::new(1.34, 0.24, 0.78),
        Quat::IDENTITY,
        limestone_warm,
        Surface::ParkSetts,
    );
    pb.mesh.surface_oriented_box(
        base + Vec3::new(clx, 0.65, clz),
        Vec3::new(1.28, 0.11, 0.72),
        Quat::IDENTITY,
        limestone,
        Surface::ParkSetts,
    );
    // Bright warm-limestone monument shaft + recessed dark-bronze corner pilasters & brass belt bands.
    pb.mesh.surface_oriented_box(
        base + Vec3::new(clx, 1.84, clz),
        Vec3::new(1.20, 2.26, 0.56),
        Quat::IDENTITY,
        limestone,
        Surface::ParkSetts,
    );
    for sx in [-0.57_f32, 0.57] {
        pb.mesh.surface_oriented_box(
            base + Vec3::new(clx + sx, 1.84, clz),
            Vec3::new(0.085, 2.26, 0.62),
            Quat::IDENTITY,
            bronze,
            Surface::TowerDressedStone,
        );
    }
    for &by in &[1.22_f32, 2.50_f32] {
        pb.mesh.surface_oriented_box(
            base + Vec3::new(clx, by, clz),
            Vec3::new(1.28, 0.052, 0.64),
            Quat::IDENTITY,
            brass_bright,
            Surface::TowerDressedStone,
        );
    }
    pb.mesh.surface_oriented_box(
        base + Vec3::new(clx, 1.86, clz + 0.295),
        Vec3::new(1.12, 0.64, 0.024),
        Quat::IDENTITY,
        bronze_deep,
        Surface::TowerDressedStone,
    );
    pb.mesh.add_sign(DiegeticSign::new(
        base + Vec3::new(clx, 1.86, clz + 0.312),
        Quat::IDENTITY,
        1.06,
        0.56,
        SignStyle::BrushedBrass,
        [
            "CIVIC COMMONS PLAZA",
            "N: GRAND CENTRAL | E: HIGH STREET",
            "W: FARMERS MARKET & ROASTERY",
        ],
    ));
    // Sculpted warm-limestone cornice capital & burnished-bronze pedestal neck.
    pb.mesh.surface_oriented_box(
        base + Vec3::new(clx, 3.04, clz),
        Vec3::new(1.36, 0.16, 0.74),
        Quat::IDENTITY,
        limestone,
        Surface::ParkSetts,
    );
    pb.mesh.surface_oriented_box(
        base + Vec3::new(clx, 3.145, clz),
        Vec3::new(1.26, 0.045, 0.66),
        Quat::IDENTITY,
        brass_bright,
        Surface::TowerDressedStone,
    );
    pb.surface_tapered(
        base + Vec3::new(clx, 3.16, clz),
        Vec3::new(0.46, 0.34, 0.46),
        0.78,
        bronze,
        Surface::TowerDressedStone,
    );
    // Chamfered 4-sided burnished-bronze clock drum (`y = 3.48..4.34`).
    let clock_cy = 3.91_f32;
    for rot_y in [0.0_f32, FRAC_PI_4] {
        let w_drum = if rot_y == 0.0 { 0.86 } else { 0.76 };
        pb.mesh.surface_oriented_box(
            base + Vec3::new(clx, clock_cy, clz),
            Vec3::new(w_drum, 0.86, w_drum),
            Quat::from_rotation_y(rot_y),
            bronze,
            Surface::TowerDressedStone,
        );
    }
    let raw_min_ang = (f32::from(minute_of_day % 60) / 60.0) * TAU;
    let raw_hr_ang = (f32::from(minute_of_day % 720) / 720.0) * TAU;
    let sep = (raw_min_ang - raw_hr_ang).rem_euclid(TAU);
    let (hr_ang, min_ang) =
        if (sep - FRAC_PI_2).abs() < 0.28 || (sep - 3.0 * FRAC_PI_2).abs() < 0.28 {
            (-0.90_f32, 1.05_f32)
        } else {
            (raw_hr_ang, raw_min_ang)
        };
    for face_i in 0..4 {
        let frot = Quat::from_rotation_y(face_i as f32 * FRAC_PI_2);
        let fp = |lx: f32, ly: f32, lz: f32| {
            base + Vec3::new(clx, clock_cy, clz) + frot * Vec3::new(lx, ly, lz)
        };
        for dr in [0.0_f32, FRAC_PI_4] {
            pb.mesh.surface_oriented_box(
                fp(0.0, 0.0, 0.436),
                Vec3::new(0.56, 0.56, 0.016),
                frot * Quat::from_rotation_z(dr),
                dial_ivory,
                Surface::ParkSetts,
            );
        }
        for seg in 0..8 {
            let a = (seg as f32 + 0.5) * TAU / 8.0;
            pb.mesh.surface_oriented_box(
                fp(a.sin() * 0.31, a.cos() * 0.31, 0.448),
                Vec3::new(0.26, 0.044, 0.024),
                frot * Quat::from_rotation_z(-a),
                brass_bright,
                Surface::TowerDressedStone,
            );
        }
        for tick in 0..12 {
            let ta = tick as f32 * TAU / 12.0;
            let major = tick % 3 == 0;
            let tr = if major { 0.235 } else { 0.245 };
            let tl = if major { 0.068 } else { 0.045 };
            pb.mesh.surface_oriented_box(
                fp(ta.sin() * tr, ta.cos() * tr, 0.449),
                Vec3::new(if major { 0.022 } else { 0.014 }, tl, 0.012),
                frot * Quat::from_rotation_z(-ta),
                steel,
                Surface::TowerDressedStone,
            );
        }
        for (ang, len, wid, z_off) in [
            (hr_ang, 0.165_f32, 0.028_f32, 0.454_f32),
            (min_ang, 0.235_f32, 0.020_f32, 0.458_f32),
        ] {
            pb.mesh.surface_oriented_box(
                fp(ang.sin() * (len * 0.44), ang.cos() * (len * 0.44), z_off),
                Vec3::new(wid, len, 0.012),
                frot * Quat::from_rotation_z(-ang),
                steel,
                Surface::TowerDressedStone,
            );
        }
        pb.mesh.surface_oriented_box(
            fp(0.0, 0.0, 0.463),
            Vec3::new(0.052, 0.052, 0.018),
            frot,
            brass_bright,
            Surface::TowerDressedStone,
        );
    }
    pb.surface_tapered(
        base + Vec3::new(clx, 4.34, clz),
        Vec3::new(0.92, 0.24, 0.92),
        0.42,
        bronze,
        Surface::TowerDressedStone,
    );
    pb.mesh.surface_box(
        base + Vec3::new(clx, 4.71, clz),
        Vec3::new(0.30, 0.26, 0.30),
        globe,
        Surface::ParkSetts,
    );
    pb.surface_tapered(
        base + Vec3::new(clx, 4.84, clz),
        Vec3::new(0.36, 0.18, 0.36),
        0.10,
        brass_bright,
        Surface::TowerDressedStone,
    );

    // 10. Seasonal fallen golden/copper leaf scatter drifting along the reflecting basin promenade & benches.
    if !snow.active && lod != Lod::Far {
        for (li, &(ang, dist)) in [
            (0.45_f32, 3.38_f32),
            (1.32, 3.45),
            (2.28, 3.32),
            (3.40, 3.44),
            (4.55, 3.35),
            (5.58, 3.42),
        ]
        .iter()
        .enumerate()
        {
            let lx = cx + ang.sin() * dist;
            let lz = cz + ang.cos() * dist;
            emit_fallen_leaf_scatter(
                pb.mesh,
                base + Vec3::new(lx, 0.214, lz),
                0.78,
                0.78,
                if lod == Lod::Near { 12 } else { 5 },
                false,
                Surface::ClinicalPlaster,
                0x1EAF_A000 + li as u64 * 67,
            );
        }
        // Subtle wind-drifted golden leaves along the north pergola & south bench kerbs.
        emit_fallen_leaf_scatter(
            pb.mesh,
            base + Vec3::new(cx - 3.6, 0.209, 2.25),
            1.45,
            0.75,
            if lod == Lod::Near { 16 } else { 6 },
            false,
            Surface::ClinicalPlaster,
            0x1EAF_B001,
        );
        emit_fallen_leaf_scatter(
            pb.mesh,
            base + Vec3::new(cx + 3.6, 0.209, d - 2.25),
            1.45,
            0.75,
            if lod == Lod::Near { 16 } else { 6 },
            false,
            Surface::ClinicalPlaster,
            0x1EAF_B002,
        );
    }

    // 11. Winter windward snow drifts tucked against north pergola & perimeter parapets when snowpack is active.
    if snow.active {
        let snow_tint = color([0.95, 0.97, 1.0], 1.0);
        let drift_h = snow.windward_eave_drift_height_m.clamp(0.18, 0.42);
        pb.mesh.surface_box(
            base + Vec3::new(
                8.0,
                3.22 + snow.roof_snow_cap_thickness_m.clamp(0.06, 0.16) * 0.5,
                1.73,
            ),
            Vec3::new(5.1, snow.roof_snow_cap_thickness_m.clamp(0.06, 0.16), 2.15),
            snow_tint,
            Surface::Felt,
        );
        for &(sx0, sx1) in &[(0.15_f32, 5.20), (10.80, w - 0.15)] {
            pb.mesh.surface_box(
                base + Vec3::new((sx0 + sx1) * 0.5, 0.20 + drift_h * 0.40, 0.58),
                Vec3::new((sx1 - sx0).max(0.5), drift_h * 0.80, 0.85),
                snow_tint,
                Surface::Felt,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::sample_civic_plaza_local_surface;

    fn calm_winter_no_snow() -> worldgen::WinterSnowDriftProfile {
        worldgen::WinterSnowDriftProfile::evaluate(1, 7.0, 0.2, 28.0, false, 42)
    }

    #[test]
    fn civic_plaza_reflecting_basin_and_tree_islands_match_non_walkable_envelope() {
        let mut batch = Batch::default();
        let mut imports = Vec::new();
        let w = 16.0_f32;
        let d = 16.0_f32;
        build_civic_plaza(
            &mut batch,
            Some(&mut imports),
            Vec3::ZERO,
            w,
            d,
            false,
            16 * 60 + 30,
            calm_winter_no_snow(),
            Lod::Near,
        );

        let basin = CIVIC_BASIN_LAYOUT;
        assert!(
            basin.water_y > basin.bed_y + 0.15,
            "reflecting basin must carry physical water depth above its dark slate floor"
        );
        assert!(
            basin.coping_top_y > basin.water_y && basin.coping_top_y - basin.water_y <= 0.08,
            "architectural reflecting basin coping should sit sleekly 4..8 cm proud of water"
        );
        assert!(
            batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::PoolWater),
            "civic plaza must emit reflective PoolWater basin geometry"
        );
        assert!(
            batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::TowerDressedStone),
            "civic plaza must emit dark slate-stone basin floor & coping geometry"
        );
        assert_eq!(
            imports.len(),
            4,
            "four corner shade trees must remain anchored for ArchViz Bayer sightline dither"
        );

        // Both circular tree-island planters must sit strictly inside the inner water octagon
        // and rise proud above the water surface.
        for &([dx, dz], island_r, island_top_y) in &basin.islands {
            let max_reach = dx.hypot(dz) + island_r;
            assert!(
                max_reach < basin.water_apothem - 0.15,
                "circular tree-island planter reaches {max_reach:.2} m (>= inner basin {:.2} m)",
                basin.water_apothem
            );
            assert!(
                island_top_y > basin.water_y + 0.08,
                "circular tree-island rim ({island_top_y:.3}) must rise above water ({:.3})",
                basin.water_y
            );
            // Sample around the island perimeter: all points must be inside the non-walkable central basin.
            for k in 0..8 {
                let a = k as f32 * TAU / 8.0;
                let sample = sample_civic_plaza_local_surface(
                    [
                        w * 0.5 + dx + a.cos() * island_r,
                        d * 0.5 + dz + a.sin() * island_r,
                    ],
                    w,
                    d,
                );
                assert!(
                    !sample.walkable,
                    "tree-island planter point must remain strictly inside non-walkable central basin"
                );
            }
        }
    }

    #[test]
    fn civic_plaza_botanical_clusters_and_fallen_leaves_cover_multiple_pbr_surfaces() {
        let mut batch = Batch::default();
        build_civic_plaza(
            &mut batch,
            None,
            Vec3::ZERO,
            16.0,
            16.0,
            false,
            16 * 60 + 30,
            calm_winter_no_snow(),
            Lod::Near,
        );

        for required in [
            Surface::PoolWater,
            Surface::TowerDressedStone,
            Surface::ParkSetts,
            Surface::CornerClaySetts,
            Surface::Oak,
            Surface::GardenMulch,
            Surface::GroundedBark,
            Surface::CutTurf,
            Surface::Terrazzo,
        ] {
            assert!(
                batch.surface_quads.iter().any(|&(_, s)| s == required),
                "civic plaza must use textured PBR surface {required:?}"
            );
        }

        // Verify massed blue-violet hydrangeas, pink blossom accents, green foliage, and golden leaves.
        let blue_bloom_verts = batch
            .colors
            .iter()
            .filter(|c| c[2] > c[1] * 1.35 && c[2] > 0.35)
            .count();
        let pink_bloom_verts = batch
            .colors
            .iter()
            .filter(|c| c[0] > 0.55 && c[2] > 0.30 && c[0] > c[1] * 1.15)
            .count();
        let golden_leaf_verts = batch
            .colors
            .iter()
            .filter(|c| c[0] > 0.45 && c[1] > 0.22 && c[2] < 0.14)
            .count();
        assert!(
            blue_bloom_verts >= 200,
            "expected rich massed blue-violet hydrangea clusters, got {blue_bloom_verts} verts"
        );
        assert!(
            pink_bloom_verts >= 60,
            "expected pink blossoming accent canopy clusters, got {pink_bloom_verts} verts"
        );
        assert!(
            golden_leaf_verts >= 60,
            "expected seasonal golden/copper fallen leaf scatter, got {golden_leaf_verts} verts"
        );
    }

    #[test]
    fn civic_plaza_walkways_cardinal_entrances_and_crowd_spots_have_zero_obstruction() {
        let mut batch = Batch::default();
        build_civic_plaza(
            &mut batch,
            None,
            Vec3::ZERO,
            16.0,
            16.0,
            false,
            16 * 60 + 30,
            calm_winter_no_snow(),
            Lod::Near,
        );

        // Key walkable promenade corridors: 4 cardinal entrance axes, south council huddle zone,
        // and open quadrant walkways (must have 0 pedestrian-height solid geometry `0.25..2.45 m`).
        let walkable_corridors: [(f32, f32, f32); 12] = [
            (8.0, 1.6, 0.65),  // Under north pergola opening
            (8.0, 3.8, 0.55),  // North promenade apron
            (8.0, 12.2, 0.70), // South CivicGroupCircle promenade
            (8.0, 14.8, 0.70), // South cardinal entrance
            (1.6, 8.0, 0.70),  // West cardinal entrance
            (3.6, 8.0, 0.50),  // West promenade walkway
            (14.4, 8.0, 0.70), // East cardinal entrance
            (12.4, 8.0, 0.50), // East promenade walkway
            (6.2, 12.2, 0.50), // Crowd spot SW
            (9.8, 12.2, 0.50), // Crowd spot SE
            (6.4, 3.6, 0.45),  // Crowd spot NW
            (9.6, 3.6, 0.45),  // Crowd spot NE
        ];

        for &(wx, wz, clear_r) in &walkable_corridors {
            let sample = sample_civic_plaza_local_surface([wx, wz], 16.0, 16.0);
            assert!(
                sample.walkable,
                "corridor probe ({wx}, {wz}) must be walkable in worldgen plaza oracle"
            );
            let obstructed = batch.positions.chunks_exact(4).any(|quad| {
                let mut q_min_y = f32::INFINITY;
                let mut q_max_y = f32::NEG_INFINITY;
                let mut cx = 0.0_f32;
                let mut cz = 0.0_f32;
                for p in quad {
                    q_min_y = q_min_y.min(p[1]);
                    q_max_y = q_max_y.max(p[1]);
                    cx += p[0] * 0.25;
                    cz += p[2] * 0.25;
                }
                // Check pedestrian collision height band `0.25..2.45 m` (strictly above flush
                // `0.205..0.218 m` promenade pavers/leaves and below `>= 2.85 m` overhead pergola).
                q_max_y > 0.25 && q_min_y < 2.45 && (cx - wx).hypot(cz - wz) < clear_r
            });
            assert!(
                !obstructed,
                "walkable promenade corridor ({wx}, {wz}) r={clear_r} obstructed by pedestrian-height geometry"
            );
        }
    }

    #[test]
    fn civic_plaza_architectural_bollards_frame_basin_and_entrances_without_obstructing_walkways() {
        let w = 16.0_f32;
        let d = 16.0_f32;
        let anchors = civic_plaza_bollard_anchors(w, d);
        assert_eq!(anchors.len(), CIVIC_PLAZA_BOLLARD_COUNT);
        for &(bx, bz, by0, bh) in &anchors {
            assert!(
                by0 >= 0.20 && (0.65..=0.90).contains(&bh),
                "architectural bollard ({bx:.2}, {bz:.2}) height {bh:.2} m should stay low-profile"
            );
            // Every bollard must sit strictly inside a non-walkable plaza zone (basin coping lip or
            // perimeter parapet) so zero pedestrians collide and all 4 cardinal entrances stay open.
            let sample = sample_civic_plaza_local_surface([bx, bz], w, d);
            assert!(
                !sample.walkable,
                "courtyard bollard at ({bx:.2}, {bz:.2}) must remain inside a non-walkable architectural edge"
            );
            // Cardinal entrance axes (`5.45..10.55` at outer edges) must remain 100% open.
            let at_outer_edge = bx < 0.5 || bx > w - 0.5 || bz < 0.5 || bz > d - 0.5;
            if at_outer_edge {
                assert!(
                    !(5.45..=10.55).contains(&bx) && !(5.45..=10.55).contains(&bz),
                    "outer bollard ({bx:.2}, {bz:.2}) must not intrude into cardinal entrance opening"
                );
            }
        }

        let mut batch = Batch::default();
        build_civic_plaza(
            &mut batch,
            None,
            Vec3::ZERO,
            w,
            d,
            true,
            21 * 60 + 14,
            calm_winter_no_snow(),
            Lod::Near,
        );
        assert!(
            batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::ClinicalPlaster),
            "courtyard bollards, globe diffusers, and floral domes must emit textured ClinicalPlaster quads"
        );
    }

    #[test]
    fn civic_plaza_concentric_apron_rings_and_promenade_pavers_have_zero_coplanar_z_overlap() {
        let mut batch = Batch::default();
        let w = 16.0_f32;
        let d = 16.0_f32;
        build_civic_plaza(
            &mut batch,
            None,
            Vec3::ZERO,
            w,
            d,
            false,
            16 * 60 + 30,
            calm_winter_no_snow(),
            Lod::Near,
        );

        // Extract every upward-facing promenade paver quad (`y in [0.205, 0.213]`) emitted across
        // the octagonal apron rings, radial basalt joints, terracotta inlays, cardinal runners,
        // perimeter kerb headers, and corner planter borders.
        let mut promenade_quads: Vec<([Vec2; 4], f32, Surface)> = Vec::new();
        for &(index_start, surf) in &batch.surface_quads {
            if !matches!(
                surf,
                Surface::Terrazzo | Surface::ParkSetts | Surface::CornerClaySetts
            ) {
                continue;
            }
            let base_v = batch.indices[index_start] as usize;
            let n = Vec3::from_array(batch.normals[base_v]);
            if n.y < 0.95 {
                continue;
            }
            let pts: [Vec3; 4] =
                std::array::from_fn(|k| Vec3::from_array(batch.positions[base_v + k]));
            let y_avg = pts.iter().map(|p| p.y).sum::<f32>() * 0.25;
            if !(0.205..=0.213).contains(&y_avg) {
                continue;
            }
            // All promenade paving quads must sit cleanly +5..+9 mm proud of CivicPlazaFlagstones2K (0.202).
            assert!(
                (0.207..=0.212).contains(&y_avg),
                "promenade paver quad at index {index_start} ({surf:?}) y={y_avg:.4} outside clean relief band above 0.202"
            );
            promenade_quads.push((pts.map(|p| Vec2::new(p.x, p.z)), y_avg, surf));
        }

        // Verify all 4 concentric octagonal apron rings (inner kerb, inner limestone, terracotta
        // clay-sett inlay, outer limestone border) + 8 radial joints are present around center.
        let cx = w * 0.5;
        let cz = d * 0.5;
        let oct_apothem = |p: Vec2| -> f32 {
            const OCT_COS: f32 = 0.923_879_5;
            const OCT_SIN: f32 = 0.382_683_4;
            let adx = (p.x - cx).abs();
            let adz = (p.y - cz).abs();
            adx.max(adz) * OCT_COS + adx.min(adz) * OCT_SIN
        };
        let apron_terracotta = promenade_quads
            .iter()
            .filter(|(q, _, s)| {
                let c = (q[0] + q[1] + q[2] + q[3]) * 0.25;
                *s == Surface::CornerClaySetts && (3.20..=3.52).contains(&oct_apothem(c))
            })
            .count();
        let apron_terrazzo = promenade_quads
            .iter()
            .filter(|(q, _, s)| {
                let c = (q[0] + q[1] + q[2] + q[3]) * 0.25;
                *s == Surface::Terrazzo && (3.00..=3.78).contains(&oct_apothem(c))
            })
            .count();
        assert_eq!(
            apron_terracotta, 32,
            "expected 8 sides x 4 subdivided terracotta inlay quads in octagonal apron"
        );
        assert_eq!(
            apron_terrazzo, 64,
            "expected inner + outer pale-limestone octagonal apron rings (2 x 32 quads)"
        );

        // Exact 2D convex-polygon Separating Axis Theorem overlap check (with 0.5 mm tolerance for
        // watertight shared edges). Zero pairs of promenade paver quads may have overlapping interior area!
        let quads_overlap_2d = |a: &[Vec2; 4], b: &[Vec2; 4]| -> bool {
            const EPS: f32 = 5e-4;
            for poly in [a, b] {
                for i in 0..4 {
                    let edge = poly[(i + 1) % 4] - poly[i];
                    let len = edge.length();
                    if len < 1e-6 {
                        continue;
                    }
                    let axis = Vec2::new(-edge.y / len, edge.x / len);
                    let (mut min_a, mut max_a) = (f32::INFINITY, f32::NEG_INFINITY);
                    for p in a {
                        let proj = p.dot(axis);
                        min_a = min_a.min(proj);
                        max_a = max_a.max(proj);
                    }
                    let (mut min_b, mut max_b) = (f32::INFINITY, f32::NEG_INFINITY);
                    for p in b {
                        let proj = p.dot(axis);
                        min_b = min_b.min(proj);
                        max_b = max_b.max(proj);
                    }
                    if max_a <= min_b + EPS || max_b <= min_a + EPS {
                        return false;
                    }
                }
            }
            true
        };

        for i in 0..promenade_quads.len() {
            for j in (i + 1)..promenade_quads.len() {
                assert!(
                    !quads_overlap_2d(&promenade_quads[i].0, &promenade_quads[j].0),
                    "coplanar Z-fighting detected between promenade quad {i} ({:?} y={:.4} {:?}) and quad {j} ({:?} y={:.4} {:?})",
                    promenade_quads[i].2,
                    promenade_quads[i].1,
                    promenade_quads[i].0,
                    promenade_quads[j].2,
                    promenade_quads[j].1,
                    promenade_quads[j].0,
                );
            }
        }

        // Also confirm the chamfered octagonal basin coping emits angled sky-catching bevel quads.
        let bevel_quads = batch
            .surface_quads
            .iter()
            .filter(|&&(index_start, surf)| {
                if surf != Surface::TowerDressedStone {
                    return false;
                }
                let base_v = batch.indices[index_start] as usize;
                let n = Vec3::from_array(batch.normals[base_v]);
                let y_avg = (0..4).map(|k| batch.positions[base_v + k][1]).sum::<f32>() * 0.25;
                (0.498..=0.512).contains(&y_avg) && n.y > 0.25 && n.y < 0.96
            })
            .count();
        assert_eq!(
            bevel_quads, 16,
            "octagonal basin coping must emit 8 outer + 8 inner chamfered bevel quads"
        );
    }

    #[test]
    fn civic_plaza_climbing_ivy_adorns_pergola_and_planter_walls_without_obstructing_walkways_or_apron()
     {
        let mut batch = Batch::default();
        let w = 16.0_f32;
        let d = 16.0_f32;
        build_civic_plaza(
            &mut batch,
            None,
            Vec3::ZERO,
            w,
            d,
            false,
            16 * 60 + 30,
            calm_winter_no_snow(),
            Lod::Near,
        );

        let cx = w * 0.5;
        let cz = d * 0.5;
        let oct_apothem = |x: f32, z: f32| -> f32 {
            const OCT_COS: f32 = 0.923_879_5;
            const OCT_SIN: f32 = 0.382_683_4;
            let adx = (x - cx).abs();
            let adz = (z - cz).abs();
            adx.max(adz) * OCT_COS + adx.min(adz) * OCT_SIN
        };

        let mut pergola_column_bark = 0usize;
        let mut pergola_column_leaves = 0usize;
        let mut pergola_lintel_leaves = 0usize;
        let mut planter_wall_ivy = 0usize;

        for &(index_start, surf) in &batch.surface_quads {
            if !matches!(surf, Surface::GroundedBark | Surface::CutTurf) {
                continue;
            }
            let base_v = batch.indices[index_start] as usize;
            let mut qx = 0.0_f32;
            let mut qy = 0.0_f32;
            let mut qz = 0.0_f32;
            let mut q_min_y = f32::INFINITY;
            for k in 0..4 {
                let p = batch.positions[base_v + k];
                qx += p[0] * 0.25;
                qy += p[1] * 0.25;
                qz += p[2] * 0.25;
                q_min_y = q_min_y.min(p[1]);
            }

            // 1. North pergola column ivy (`y in [0.40..2.88]` hugging the 4 posts).
            let near_pergola_post = [
                (5.63_f32, 0.93_f32),
                (10.37, 0.93),
                (5.63, 2.53),
                (10.37, 2.53),
            ]
            .iter()
            .any(|&(px, pz)| (qx - px).hypot(qz - pz) <= 0.30);
            if near_pergola_post && (0.40..=2.88).contains(&qy) {
                if surf == Surface::GroundedBark {
                    pergola_column_bark += 1;
                } else {
                    pergola_column_leaves += 1;
                }
            }

            // 2. North pergola lintel ivy (`y >= 2.55`, `x in [5.50..10.50]`, `z in [0.75..2.80]`).
            if (5.50..=10.50).contains(&qx) && (0.75..=2.80).contains(&qz) && qy >= 2.55 {
                if surf == Surface::CutTurf {
                    pergola_lintel_leaves += 1;
                }
                // Central pergola walkway span (`x in [6.0..10.0]`) must preserve full headroom!
                if (6.0..=10.0).contains(&qx) {
                    assert!(
                        q_min_y >= 2.55,
                        "pergola lintel ivy at ({qx:.2}, {qy:.2}, {qz:.2}) dropped below 2.55 m headroom (min_y={q_min_y:.2})"
                    );
                }
            }

            // 3. Corner stone planter courtyard-facing retaining wall ivy (`x near 4.07 or 11.93`, `y in [0.24..0.68]`).
            let on_planter_retaining_face = ((qx - 4.13).abs() <= 0.22
                || (qx - 11.87).abs() <= 0.22)
                && ((1.75..=3.75).contains(&qz) || (12.25..=14.25).contains(&qz))
                && (0.24..=0.68).contains(&qy);
            if on_planter_retaining_face {
                planter_wall_ivy += 1;
                // Strictly clear of the concentric octagonal terracotta/limestone apron rings (`<= 3.74 m`).
                let ap = oct_apothem(qx, qz);
                assert!(
                    ap > 4.20,
                    "planter retaining wall ivy ({qx:.2}, {qz:.2}) must stay clear of octagonal apron (ap={ap:.2})"
                );
            }
        }

        assert!(
            pergola_column_bark >= 250 && pergola_column_leaves >= 450,
            "north pergola columns must carry climbing GroundedBark stems ({pergola_column_bark}) and CutTurf ivy sprays ({pergola_column_leaves})"
        );
        assert!(
            pergola_lintel_leaves >= 120,
            "north pergola lintels must carry trailing CutTurf ivy sprays ({pergola_lintel_leaves})"
        );
        assert!(
            planter_wall_ivy >= 200,
            "corner stone planter retaining walls must carry climbing ivy ({planter_wall_ivy} quads)"
        );
    }
}
