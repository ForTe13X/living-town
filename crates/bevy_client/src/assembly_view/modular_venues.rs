//! Report 17 Phase `v9a`: single shared parametric assembler driven strictly by declarative RON
//! `TierSpec`, `ThemeSpec`, and `ModuleSpec[]` entries (zero per-subtype Rust enums).
//!
//! Renders paired roof-on multi-storey exteriors (`output.exterior.ground`) and poché-capped
//! cutaway interiors (`output.cutaway` + `grounded_prop_y` `interior_imports` + `interior_lights`)
//! across `Dining` (food truck, fast casual, neighborhood bistro, fine dining), `Lodging`
//! (capsule hostel, motor lodge, family inn, boutique mansion, courtyard resort, skyscraper tower),
//! and `Nightlife` (pub, cocktail lounge, jazz club, cabaret theater, nightclub).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use crate::Lod;
use bevy::prelude::*;
use sandbox_world::Sandbox;
use worldgen::{
    ChunkCoord,
    regional::{
        AwningStyle, ModulePainterKind, ModuleSpec, PlacedVariantSite, RegionalWorld, ShellKind,
        ThemeSpec, TierSpec, VariantSurfaceHint, core_variant_registry,
    },
};

use super::{
    Batch, FLOOR, ImportedFixture, Surface, Tint, color, facade::BuildingGeometry, ground,
    r2_props, work_block,
};
use crate::scene_kit::fixture_catalog::grounded_prop_y;

#[inline]
fn rgb(t: (f32, f32, f32)) -> Tint {
    color([t.0, t.1, t.2], 1.0)
}

#[inline]
fn scale_tint(t: Tint, k: f32) -> Tint {
    [
        (t[0] * k).clamp(0.0, 1.0),
        (t[1] * k).clamp(0.0, 1.0),
        (t[2] * k).clamp(0.0, 1.0),
        t[3],
    ]
}

/// v21: Dynamic validated GLB catalog lookup (replaces the legacy 11-model whitelist so any pure-data
/// extension pack can bind any verified `.glb` fixture under `assets/kits/models/`).
fn known_fixture_path(model: &str) -> Option<&'static str> {
    if !model.starts_with("kits/models/")
        || !model.ends_with(".glb")
        || model.contains("..")
        || model.contains('\\')
    {
        return None;
    }
    static CACHE: OnceLock<Mutex<HashMap<String, Option<&'static str>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = cache.lock().ok()?;
    if let Some(&cached) = guard.get(model) {
        return cached;
    }
    let resolved = Path::new("assets")
        .join(model)
        .is_file()
        .then(|| -> &'static str { Box::leak(model.to_owned().into_boxed_str()) });
    guard.insert(model.to_owned(), resolved);
    resolved
}

#[inline]
fn resolve_surface_hint(hint: VariantSurfaceHint, fallback: Surface) -> Surface {
    match hint {
        VariantSurfaceHint::Auto => fallback,
        VariantSurfaceHint::Brick => Surface::Brick,
        VariantSurfaceHint::Limestone => Surface::ResidentialLimestone,
        VariantSurfaceHint::Limewash => Surface::UpperLimewash,
        VariantSurfaceHint::DressedStone => Surface::TowerDressedStone,
        VariantSurfaceHint::Slate => Surface::Slate,
        VariantSurfaceHint::Oak => Surface::Oak,
        VariantSurfaceHint::Terrazzo => Surface::Terrazzo,
        VariantSurfaceHint::Concrete => Surface::Concrete,
        VariantSurfaceHint::Steel => Surface::Sheet,
    }
}

struct Pen<'a> {
    mesh: &'a mut Batch,
    base: Vec3,
    wall_hint: VariantSurfaceHint,
    facing: u8,
    local_w: f32,
    local_d: f32,
}

#[inline]
fn facing_to_world_pt(base: Vec3, facing: u8, local_w: f32, local_d: f32, pt: Vec3) -> Vec3 {
    let mapped = match facing % 4 {
        0 => pt,
        1 => Vec3::new(local_d - pt.z, pt.y, pt.x),
        2 => Vec3::new(local_w - pt.x, pt.y, local_d - pt.z),
        _ => Vec3::new(pt.z, pt.y, local_w - pt.x),
    };
    base + mapped
}

#[inline]
fn facing_quat(facing: u8) -> Quat {
    match facing % 4 {
        0 => Quat::IDENTITY,
        1 => Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
        2 => Quat::from_rotation_y(std::f32::consts::PI),
        _ => Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
    }
}

/// Compute the render-local `(position, rotation)` for the live swappable `OPEN`/`CLOSED` door
/// status plaque on an enclosed modular venue (`None` for open-air sites).
pub(super) fn status_plaque_anchor(
    site: &PlacedVariantSite,
    origin: worldgen::Point,
    base_y: f32,
) -> Option<(Vec3, Quat)> {
    if site.is_open_air {
        return None;
    }
    let world_w = (site.max.x - site.min.x).max(4) as f32;
    let world_d = (site.max.y - site.min.y).max(4) as f32;
    let (local_w, local_d) = if site.facing % 2 == 1 {
        (world_d, world_w)
    } else {
        (world_w, world_d)
    };
    let base = ground(site.min) - ground(origin) + Vec3::new(-0.5, base_y + FLOOR, -0.5);
    let local = Vec3::new(
        (local_w * 0.5 + 1.38).min(local_w - 0.65),
        1.94,
        local_d + 0.145,
    );
    Some((
        facing_to_world_pt(base, site.facing, local_w, local_d, local),
        facing_quat(site.facing),
    ))
}

impl Pen<'_> {
    #[inline]
    fn pt(&self, local: Vec3) -> Vec3 {
        facing_to_world_pt(self.base, self.facing, self.local_w, self.local_d, local)
    }

    #[inline]
    fn rot(&self) -> Quat {
        facing_quat(self.facing)
    }

    #[inline]
    fn rect(&mut self, x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32, tint: Tint) {
        let sx = (x1 - x0).abs();
        let sy = (y1 - y0).abs();
        let sz = (z1 - z0).abs();
        if sx < 1e-4 || sy < 1e-4 || sz < 1e-4 {
            return;
        }
        let center = self.pt(Vec3::new((x0 + x1) * 0.5, (y0 + y1) * 0.5, (z0 + z1) * 0.5));
        let size = if self.facing % 2 == 1 {
            Vec3::new(sz, sy, sx)
        } else {
            Vec3::new(sx, sy, sz)
        };
        // Route architectural masses (>= 0.40 m) through real PBR masonry/plaster/wood/steel materials
        // honoring optional RON `VariantPalette.wall_surface` overrides.
        if sx >= 0.40 || sy >= 0.40 || sz >= 0.40 {
            let luma = 0.2126 * tint[0] + 0.7152 * tint[1] + 0.0722 * tint[2];
            let auto_surface = if luma > 0.65 {
                Surface::UpperLimewash
            } else if tint[0] > tint[2] * 1.25 && luma > 0.22 {
                Surface::Oak
            } else {
                Surface::ResidentialLimestone
            };
            let surface = if sx.max(sz) >= 1.2 && sy >= 1.8 {
                resolve_surface_hint(self.wall_hint, auto_surface)
            } else {
                auto_surface
            };
            self.mesh.surface_box(center, size, tint, surface);
        } else {
            self.mesh.surface_box(center, size, tint, Surface::Concrete);
        }
    }

    #[inline]
    fn facade_glass_south(&mut self, x0: f32, x1: f32, y0: f32, y1: f32, z: f32, tint: Tint) {
        let bot = color([tint[0] * 0.78, tint[1] * 0.78, tint[2] * 0.78], 1.0);
        let rot = self.rot();
        self.mesh.projected_surface_face_colors(
            [
                self.pt(Vec3::new(x0, y0, z)),
                self.pt(Vec3::new(x1, y0, z)),
                self.pt(Vec3::new(x1, y1, z)),
                self.pt(Vec3::new(x0, y1, z)),
            ],
            [bot, bot, tint, tint],
            Surface::FacadeGlass,
            super::surfaces::SurfaceProjection {
                origin: self.pt(Vec3::new(x0, y1, z)),
                u: rot * Vec3::X,
                v: Vec3::NEG_Y,
            },
        );
    }

    #[inline]
    fn facade_glass_east(&mut self, x: f32, y0: f32, y1: f32, z0: f32, z1: f32, tint: Tint) {
        let bot = color([tint[0] * 0.78, tint[1] * 0.78, tint[2] * 0.78], 1.0);
        let rot = self.rot();
        self.mesh.projected_surface_face_colors(
            [
                self.pt(Vec3::new(x, y0, z1)),
                self.pt(Vec3::new(x, y0, z0)),
                self.pt(Vec3::new(x, y1, z0)),
                self.pt(Vec3::new(x, y1, z1)),
            ],
            [bot, bot, tint, tint],
            Surface::FacadeGlass,
            super::surfaces::SurfaceProjection {
                origin: self.pt(Vec3::new(x, y1, z1)),
                u: rot * Vec3::NEG_Z,
                v: Vec3::NEG_Y,
            },
        );
    }

    #[inline]
    fn up_quad(&mut self, x0: f32, x1: f32, y: f32, z0: f32, z1: f32, tint: Tint, s: Surface) {
        let p0 = self.pt(Vec3::new(x0, y, z0));
        let p1 = self.pt(Vec3::new(x0, y, z1));
        let p2 = self.pt(Vec3::new(x1, y, z1));
        let p3 = self.pt(Vec3::new(x1, y, z0));
        self.mesh.surface_face([p0, p1, p2, p3], tint, s);
    }

    #[inline]
    fn quad_ccw(&mut self, pts: [Vec3; 4], tint: Tint, s: Surface) {
        self.mesh.surface_face(
            [
                self.pt(pts[0]),
                self.pt(pts[1]),
                self.pt(pts[2]),
                self.pt(pts[3]),
            ],
            tint,
            s,
        );
    }

    fn tri_ccw(&mut self, a: Vec3, b: Vec3, c: Vec3, tint: Tint) {
        let wa = self.pt(a);
        let wb = self.pt(b);
        let wc = self.pt(c);
        self.mesh.face([wa, wb, wc, wc], tint);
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
        trim: Tint,
    ) {
        let rx0 = (x0 + inset).min((x0 + x1) * 0.5 - 0.12);
        let rx1 = (x1 - inset).max((x0 + x1) * 0.5 + 0.12);
        let rz = (z0 + z1) * 0.5;
        let a = Vec3::new(x0, y_eave, z0);
        let b = Vec3::new(x1, y_eave, z0);
        let c = Vec3::new(x1, y_eave, z1);
        let d = Vec3::new(x0, y_eave, z1);
        let r0 = Vec3::new(rx0, y_ridge, rz);
        let r1 = Vec3::new(rx1, y_ridge, rz);
        self.quad_ccw([d, c, r1, r0], tint, Surface::Slate);
        self.quad_ccw([b, a, r0, r1], scale_tint(tint, 0.84), Surface::Slate);
        self.quad_ccw([c, b, r1, r1], scale_tint(tint, 0.92), Surface::Slate);
        self.quad_ccw([a, d, r0, r0], scale_tint(tint, 0.92), Surface::Slate);
        self.rect(x0, x1, y_eave - 0.14, y_eave + 0.02, z0, z1, trim);
        self.rect(
            rx0 - 0.08,
            rx1 + 0.08,
            y_ridge - 0.04,
            y_ridge + 0.11,
            rz - 0.11,
            rz + 0.11,
            trim,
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
    ) {
        let rz = (z0 + z1) * 0.5;
        let a = Vec3::new(x0, y_eave, z0);
        let b = Vec3::new(x1, y_eave, z0);
        let c = Vec3::new(x1, y_eave, z1);
        let d = Vec3::new(x0, y_eave, z1);
        let r0 = Vec3::new(x0, y_ridge, rz);
        let r1 = Vec3::new(x1, y_ridge, rz);
        self.quad_ccw([d, c, r1, r0], tint, Surface::Slate);
        self.quad_ccw([b, a, r0, r1], scale_tint(tint, 0.82), Surface::Slate);
        let gx0 = x0 + 0.36;
        let gx1 = x1 - 0.36;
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

    fn chair(&mut self, x: f32, y0: f32, z: f32, yaw: f32, frame: Tint, pad: Tint) {
        let rot = Quat::from_rotation_y(yaw);
        let at = |lx: f32, ly: f32, lz: f32| {
            self.base + Vec3::new(x, y0, z) + rot * Vec3::new(lx, ly, lz)
        };
        for &(lx, lz) in &[(-0.16, -0.16), (0.16, -0.16), (-0.16, 0.16), (0.16, 0.16)] {
            self.mesh
                .oriented_box(at(lx, 0.22, lz), Vec3::new(0.042, 0.44, 0.042), rot, frame);
        }
        self.mesh
            .oriented_box(at(0.0, 0.45, 0.0), Vec3::new(0.40, 0.055, 0.40), rot, pad);
        self.mesh
            .oriented_box(at(0.0, 0.69, -0.17), Vec3::new(0.40, 0.40, 0.048), rot, pad);
    }

    fn planter(&mut self, x: f32, y0: f32, z: f32, r: f32, h: f32, pot: Tint) {
        let bark = color([0.34, 0.23, 0.16], 1.0);
        let soil = color([0.27, 0.19, 0.14], 1.0);
        let rim = scale_tint(pot, 1.12);
        let ph = r * 1.42;
        self.mesh.tapered(
            self.base + Vec3::new(x, y0, z),
            Vec3::new(r * 1.92, ph, r * 1.92),
            1.16,
            pot,
        );
        self.rect(
            x - r * 1.16,
            x + r * 1.16,
            y0 + ph - 0.08,
            y0 + ph + 0.05,
            z - r * 1.16,
            z + r * 1.16,
            rim,
        );
        self.rect(
            x - r * 0.96,
            x + r * 0.96,
            y0 + ph + 0.02,
            y0 + ph + 0.07,
            z - r * 0.96,
            z + r * 0.96,
            soil,
        );
        self.mesh.tapered(
            self.base + Vec3::new(x, y0 + ph + 0.04, z),
            Vec3::new(0.10, h * 0.44, 0.10),
            0.55,
            bark,
        );
        let key = (x.to_bits() as u64)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .wrapping_add((z.to_bits() as u64).rotate_left(17));
        super::civic::emit_botanical_shrub(
            self.mesh,
            self.base + Vec3::new(x, y0 + ph + h * 0.22, z),
            (r * 1.65).max(0.36),
            (h * 0.74).max(0.55),
            color([0.23, 0.47, 0.25], 1.0),
            Lod::Mid,
            key,
        );
    }

    fn pendant(&mut self, x: f32, y: f32, y_top: f32, z: f32, r: f32, shade: Tint, glow: Tint) {
        let cord = color([0.14, 0.14, 0.15], 1.0);
        self.rect(
            x - 0.015,
            x + 0.015,
            y + 0.12,
            y_top,
            z - 0.015,
            z + 0.015,
            cord,
        );
        self.mesh.tapered(
            self.base + Vec3::new(x, y, z),
            Vec3::new(r * 2.0, 0.18, r * 2.0),
            0.36,
            shade,
        );
        self.rect(
            x - r * 0.42,
            x + r * 0.42,
            y - 0.04,
            y + 0.02,
            z - r * 0.42,
            z + r * 0.42,
            glow,
        );
    }

    fn awning(&mut self, w: f32, d: f32, y: f32, theme: &ThemeSpec) {
        let a = rgb(theme.palette.awning_a);
        let b = rgb(theme.palette.awning_b);
        let dx0 = w * 0.5 - 1.15;
        let dx1 = w * 0.5 + 1.15;
        match theme.awning {
            AwningStyle::None => {}
            AwningStyle::Striped => {
                let n = ((w * 1.4).round() as usize).clamp(10, 26);
                let sw = (w - 0.4) / n as f32;
                for i in 0..n {
                    let x0 = 0.2 + i as f32 * sw;
                    let col = if i.is_multiple_of(2) { a } else { b };
                    self.quad_ccw(
                        [
                            Vec3::new(x0, y - 0.56, d + 1.62),
                            Vec3::new(x0 + sw, y - 0.56, d + 1.62),
                            Vec3::new(x0 + sw, y, d + 0.08),
                            Vec3::new(x0, y, d + 0.08),
                        ],
                        col,
                        Surface::Concrete,
                    );
                    self.rect(x0, x0 + sw, y - 0.76, y - 0.56, d + 1.58, d + 1.63, col);
                }
            }
            AwningStyle::SolidValance => {
                self.quad_ccw(
                    [
                        Vec3::new(0.4, y - 0.48, d + 1.35),
                        Vec3::new(w - 0.4, y - 0.48, d + 1.35),
                        Vec3::new(w - 0.4, y, d + 0.08),
                        Vec3::new(0.4, y, d + 0.08),
                    ],
                    a,
                    Surface::Concrete,
                );
                self.rect(0.4, w - 0.4, y - 0.66, y - 0.48, d + 1.31, d + 1.36, b);
            }
            AwningStyle::CanopyMarquee => {
                let mx0 = (dx0 - 1.65).max(0.6);
                let mx1 = (dx1 + 1.65).min(w - 0.6);
                self.rect(mx0, mx1, y - 0.14, y + 0.36, d, d + 2.25, a);
                self.rect(mx0 - 0.04, mx1 + 0.04, y + 0.34, y + 0.42, d, d + 2.29, b);
                self.rect(mx0 - 0.04, mx1 + 0.04, y - 0.18, y - 0.10, d, d + 2.29, b);
                let bulbs = ((mx1 - mx0) / 0.45) as usize;
                for i in 0..=bulbs {
                    let bx = mx0 + 0.14 + i as f32 * ((mx1 - mx0 - 0.28) / bulbs.max(1) as f32);
                    self.rect(
                        bx - 0.05,
                        bx + 0.05,
                        y + 0.05,
                        y + 0.15,
                        d + 2.25,
                        d + 2.31,
                        b,
                    );
                }
                self.rect(
                    mx0 + 0.18,
                    mx0 + 0.30,
                    0.16,
                    y - 0.12,
                    d + 1.98,
                    d + 2.10,
                    b,
                );
                self.rect(
                    mx1 - 0.30,
                    mx1 - 0.18,
                    0.16,
                    y - 0.12,
                    d + 1.98,
                    d + 2.10,
                    b,
                );
            }
            AwningStyle::LanternRow => {
                self.rect(0.3, w - 0.3, y - 0.10, y + 0.02, d, d + 0.95, a);
                let count = ((w - 1.2) / 1.15) as usize;
                for i in 0..count.max(4) {
                    let lx = 0.85 + i as f32 * ((w - 1.7) / (count.max(4) - 1) as f32);
                    let col = if i.is_multiple_of(2) {
                        b
                    } else {
                        rgb(theme.palette.window_glow)
                    };
                    self.rect(
                        lx - 0.17,
                        lx + 0.17,
                        y - 0.48,
                        y - 0.12,
                        d + 0.62,
                        d + 0.96,
                        col,
                    );
                }
            }
            AwningStyle::NeonBlade => {
                let mx0 = (dx0 - 1.3).max(0.6);
                let mx1 = (dx1 + 1.3).min(w - 0.6);
                self.rect(mx0, mx1, y - 0.08, y + 0.24, d, d + 1.85, a);
                self.rect(
                    mx0 - 0.05,
                    mx1 + 0.05,
                    y + 0.04,
                    y + 0.13,
                    d + 1.82,
                    d + 1.90,
                    b,
                );
                // Vertical illuminated neon blade sign projecting off the east street corner.
                let bh = (y + 2.6).min(7.2);
                self.rect(w, w + 1.15, 2.55, bh, d - 0.32, d - 0.12, a);
                self.rect(w + 0.10, w + 1.05, 2.70, bh - 0.15, d - 0.35, d - 0.09, b);
                self.rect(
                    w + 0.24,
                    w + 0.91,
                    2.86,
                    bh - 0.31,
                    d - 0.37,
                    d - 0.07,
                    rgb(theme.palette.accent),
                );
            }
            AwningStyle::PorteCochere => {
                let px0 = w * 0.5 - 2.9;
                let px1 = w * 0.5 + 2.9;
                let stone = rgb(theme.palette.wall_primary);
                self.rect(px0, px1, y + 0.10, y + 0.68, d, d + 3.25, stone);
                self.rect(
                    px0 - 0.14,
                    px1 + 0.14,
                    y + 0.68,
                    y + 0.88,
                    d - 0.04,
                    d + 3.40,
                    b,
                );
                self.rect(
                    px0 + 0.25,
                    px1 - 0.25,
                    y + 0.88,
                    y + 1.18,
                    d + 0.15,
                    d + 3.12,
                    a,
                );
                for &cx in &[px0 + 0.36, px0 + 1.35, px1 - 1.35, px1 - 0.36] {
                    self.rect(
                        cx - 0.19,
                        cx + 0.19,
                        0.20,
                        y + 0.12,
                        d + 2.75,
                        d + 3.13,
                        stone,
                    );
                    self.rect(cx - 0.25, cx + 0.25, 0.18, 0.36, d + 2.69, d + 3.19, b);
                }
            }
        }
    }

    fn fascia_sign(&mut self, w: f32, d: f32, y: f32, theme: &ThemeSpec) {
        let bg = rgb(theme.palette.sign_bg);
        let ink = rgb(theme.palette.sign_ink);
        let sx0 = (w * 0.14).max(1.0);
        let sx1 = (w - sx0).max(sx0 + 1.8);
        self.rect(-0.08, w + 0.08, y, y + 0.66, d - 0.02, d + 0.16, bg);
        self.rect(sx0, sx1, y + 0.06, y + 0.60, d + 0.15, d + 0.21, ink);
        let sign_w = (sx1 - sx0 - 0.14).max(1.4);
        let sign_h = 0.50;
        let bg_u8 = [
            (theme.palette.sign_bg.0 * 255.0).clamp(0.0, 255.0) as u8,
            (theme.palette.sign_bg.1 * 255.0).clamp(0.0, 255.0) as u8,
            (theme.palette.sign_bg.2 * 255.0).clamp(0.0, 255.0) as u8,
        ];
        let ink_u8 = [
            (theme.palette.sign_ink.0 * 255.0).clamp(0.0, 255.0) as u8,
            (theme.palette.sign_ink.1 * 255.0).clamp(0.0, 255.0) as u8,
            (theme.palette.sign_ink.2 * 255.0).clamp(0.0, 255.0) as u8,
        ];
        let mut lines = vec![theme.display_name.to_ascii_uppercase()];
        if !theme.menu_tags.is_empty() {
            let sub = theme
                .menu_tags
                .iter()
                .take(3)
                .map(|s| s.replace('_', " ").to_ascii_uppercase())
                .collect::<Vec<_>>()
                .join(" - ");
            lines.push(sub);
        }
        let pos = self.pt(Vec3::new((sx0 + sx1) * 0.5, y + 0.33, d + 0.235));
        self.mesh.add_sign(super::signage::DiegeticSign::new(
            pos,
            facing_quat(self.facing),
            sign_w,
            sign_h,
            super::signage::SignStyle::EnamelShopfront {
                bg: bg_u8,
                ink: ink_u8,
            },
            lines.clone(),
        ));
        // If this venue projects a Porte-Cochere / CanopyMarquee over the ground fascia,
        // mount a crisp matching sign right on the outer front face of the canopy too!
        if matches!(theme.awning, AwningStyle::CanopyMarquee) {
            let canopy_pos = self.pt(Vec3::new(w * 0.5, y + 0.16, d + 3.24));
            self.mesh.add_sign(super::signage::DiegeticSign::new(
                canopy_pos,
                facing_quat(self.facing),
                (w * 0.38).clamp(3.2, 5.4),
                0.56,
                super::signage::SignStyle::EnamelShopfront {
                    bg: bg_u8,
                    ink: ink_u8,
                },
                lines,
            ));
        }
        // Eye-level sidewalk menu / heritage brass entrance plaque beside front door!
        let plaque_pos = self.pt(Vec3::new((w * 0.5 + 1.38).min(w - 0.65), 1.48, d + 0.12));
        let mut plaque_lines = vec![theme.display_name.to_ascii_uppercase()];
        if let Some(first) = theme.menu_tags.first() {
            plaque_lines.push(first.replace('_', " ").to_ascii_uppercase());
        } else {
            plaque_lines.push("HOUSE SPECIALS".to_string());
        }
        self.mesh.add_sign(super::signage::DiegeticSign::new(
            plaque_pos,
            facing_quat(self.facing),
            0.78,
            0.52,
            super::signage::SignStyle::BrushedBrass,
            plaque_lines,
        ));
    }

    fn front_windows_and_door(&mut self, w: f32, d: f32, y0: f32, y1: f32, theme: &ThemeSpec) {
        let trim = rgb(theme.palette.wall_trim);
        let glow = rgb(theme.palette.window_glow);
        let accent = rgb(theme.palette.accent);
        let dx0 = w * 0.5 - 0.92;
        let dx1 = w * 0.5 + 0.92;
        let side_w = dx0 - 0.85;
        let bays = (side_w / 2.9).round().clamp(1.0, 3.0) as usize;
        let bw = side_w / bays as f32;
        for bi in 0..bays {
            let lx0 = 0.45 + bi as f32 * bw + 0.16;
            let lx1 = 0.45 + (bi + 1) as f32 * bw - 0.16;
            let rx0 = w - lx1;
            let rx1 = w - lx0;
            for (wx0, wx1) in [(lx0, lx1), (rx0, rx1)] {
                let frame = scale_tint(trim, 0.78);
                let glint = color([0.88, 0.94, 0.98], 0.92);
                let mid_x = (wx0 + wx1) * 0.5;
                let transom_y = y1 - (y1 - y0) * 0.26;
                // Recessed perimeter surround, glass pane, upper sky-glint strip, transom & mullion.
                self.rect(
                    wx0 - 0.08,
                    wx1 + 0.08,
                    y0 - 0.02,
                    y1 + 0.08,
                    d - 0.01,
                    d + 0.06,
                    frame,
                );
                self.rect(wx0, wx1, y0, y1, d + 0.02, d + 0.09, glow);
                self.rect(
                    wx0 + 0.08,
                    wx1 - 0.08,
                    transom_y + 0.08,
                    y1 - 0.08,
                    d + 0.08,
                    d + 0.102,
                    glint,
                );
                self.rect(mid_x - 0.04, mid_x + 0.04, y0, y1, d + 0.06, d + 0.12, trim);
                self.rect(
                    wx0,
                    wx1,
                    transom_y - 0.035,
                    transom_y + 0.035,
                    d + 0.06,
                    d + 0.12,
                    trim,
                );
                // Projecting stone sill + drip header lintel.
                self.rect(
                    wx0 - 0.11,
                    wx1 + 0.11,
                    y0 - 0.10,
                    y0 + 0.03,
                    d,
                    d + 0.17,
                    trim,
                );
                self.rect(
                    wx0 - 0.10,
                    wx1 + 0.10,
                    y1 + 0.04,
                    y1 + 0.16,
                    d,
                    d + 0.16,
                    trim,
                );
            }
        }
        // Double entry door centered south.
        self.rect(dx0, dx1, 0.16, y1 - 0.08, d - 0.01, d + 0.11, trim);
        self.rect(
            dx0 + 0.16,
            w * 0.5 - 0.07,
            y0 + 0.05,
            y1 - 0.26,
            d + 0.08,
            d + 0.13,
            glow,
        );
        self.rect(
            w * 0.5 + 0.07,
            dx1 - 0.16,
            y0 + 0.05,
            y1 - 0.26,
            d + 0.08,
            d + 0.13,
            glow,
        );
        self.rect(
            w * 0.5 - 0.08,
            w * 0.5 - 0.03,
            1.05,
            1.44,
            d + 0.13,
            d + 0.17,
            accent,
        );
        self.rect(
            w * 0.5 + 0.03,
            w * 0.5 + 0.08,
            1.05,
            1.44,
            d + 0.13,
            d + 0.17,
            accent,
        );
    }

    fn upper_window_band(&mut self, w: f32, d: f32, y_floor: f32, theme: &ThemeSpec) {
        let glass_tint = color([0.88, 0.91, 0.95], 1.0);
        let trim = rgb(theme.palette.wall_trim);
        let nx = (w / 2.75).round().clamp(3.0, 7.0) as usize;
        let step_x = (w - 1.2) / nx as f32;
        for i in 0..nx {
            let cx = 0.6 + (i as f32 + 0.5) * step_x;
            let hw = (step_x * 0.30).clamp(0.42, 0.78);
            let frame = scale_tint(trim, 0.78);
            self.rect(
                cx - hw - 0.07,
                cx + hw + 0.07,
                y_floor + 0.82,
                y_floor + 2.50,
                d - 0.01,
                d + 0.055,
                frame,
            );
            // Parallax `Surface::FacadeGlass` pane replacing matte opaque `window_glow` stickers.
            self.facade_glass_south(
                cx - hw,
                cx + hw,
                y_floor + 0.85,
                y_floor + 2.48,
                d + 0.072,
                glass_tint,
            );
            self.rect(
                cx - 0.03,
                cx + 0.03,
                y_floor + 0.85,
                y_floor + 2.48,
                d + 0.06,
                d + 0.11,
                trim,
            );
            self.rect(
                cx - hw,
                cx + hw,
                y_floor + 1.66,
                y_floor + 1.72,
                d + 0.06,
                d + 0.11,
                trim,
            );
            self.rect(
                cx - hw - 0.10,
                cx + hw + 0.10,
                y_floor + 0.76,
                y_floor + 0.88,
                d,
                d + 0.16,
                trim,
            );
            self.rect(
                cx - hw - 0.09,
                cx + hw + 0.09,
                y_floor + 2.46,
                y_floor + 2.58,
                d,
                d + 0.15,
                trim,
            );
        }
        let nz = (d / 2.85).round().clamp(2.0, 6.0) as usize;
        let step_z = (d - 1.2) / nz as f32;
        for i in 0..nz {
            let cz = 0.6 + (i as f32 + 0.5) * step_z;
            let hz = (step_z * 0.30).clamp(0.42, 0.78);
            self.rect(
                w - 0.01,
                w + 0.055,
                y_floor + 0.85,
                y_floor + 2.48,
                cz - hz,
                cz + hz,
                scale_tint(trim, 0.72),
            );
            self.facade_glass_east(
                w + 0.072,
                y_floor + 0.85,
                y_floor + 2.48,
                cz - hz,
                cz + hz,
                glass_tint,
            );
            self.rect(
                w,
                w + 0.13,
                y_floor + 0.78,
                y_floor + 0.88,
                cz - hz - 0.06,
                cz + hz + 0.06,
                trim,
            );
        }
    }
}

/// Assemble a complete standalone [`BuildingGeometry`] for any enclosed modular variation site.
pub(super) fn build_variant_geometry(
    world: &Sandbox,
    site: &PlacedVariantSite,
    coord: ChunkCoord,
) -> BuildingGeometry {
    let mut output = BuildingGeometry::default();
    if site.id.chunk() != coord {
        return output;
    }
    let reg = core_variant_registry();
    let (Some(tier), Some(theme)) = (
        reg.tier(&site.variant.tier_id),
        reg.theme(&site.variant.theme_id),
    ) else {
        return output;
    };
    let modules: Vec<&ModuleSpec> = site
        .variant
        .module_ids
        .iter()
        .filter_map(|id| reg.module(id))
        .collect();
    let origin = ground(coord.origin());
    let base = ground(site.min) - origin + Vec3::new(-0.5, FLOOR, -0.5);
    let facing = site.facing % 4;
    let world_w = (site.max.x - site.min.x) as f32;
    let world_d = (site.max.y - site.min.y) as f32;
    let (w, d) = if facing % 2 == 1 {
        (world_d, world_w)
    } else {
        (world_w, world_d)
    };
    let storeys = site.variant.storeys.max(1);
    let hour = f32::from(world.world_clock().minute_of_day % 1_440) / 60.0;
    let evening = !(6.5..18.5).contains(&hour);
    let to_world = |local: Vec3| facing_to_world_pt(base, facing, w, d, local);
    let frot = facing_quat(facing);

    build_exterior_shell(
        &mut output.exterior.ground,
        base,
        w,
        d,
        facing,
        storeys,
        tier,
        theme,
    );
    if tier.shell == ShellKind::SetbackTower {
        let shaft_levels = storeys.saturating_sub(4).max(3);
        let h_top = 6.8 + f32::from(shaft_levels) * 3.1 + 6.4;
        output.exterior_imports.push(ImportedFixture {
            path: worldgen::HIGHRISE_ROOFTOP_PENTHOUSE_ASSET,
            pose: Transform::from_translation(to_world(Vec3::new(w * 0.5, h_top + 0.38, d * 0.5)))
                .with_rotation(frot),
        });
    }
    build_cutaway_interior(&mut output.cutaway, base, w, d, facing, theme, &modules);

    // Zero-drift imported GLBs bound declaratively inside `modules.ron` (transformed cleanly by
    // the building's 4-way street-fronting `facing` orientation).
    for m in &modules {
        for fb in &m.fixture_bindings {
            if let Some(path) = known_fixture_path(&fb.model)
                && fb.support_y >= 0.80
                && fb.local_xz.0 < w - 0.6
                && fb.local_xz.1 < d - 0.6
            {
                let y = grounded_prop_y(fb.support_y, path);
                output.interior_imports.push(ImportedFixture {
                    path,
                    pose: Transform::from_translation(to_world(Vec3::new(
                        fb.local_xz.0,
                        y,
                        fb.local_xz.1,
                    )))
                    .with_rotation(frot * Quat::from_rotation_y(fb.yaw_deg.to_radians())),
                });
            }
        }
        match m.painter {
            ModulePainterKind::BanquetteBooths => {
                let cx = w - 3.02;
                let z0 = 4.90;
                let z1 = (d - 2.35).max(6.85) + 0.05;
                for (path, tz) in [
                    (r2_props::VIGNETTE_PLACE_SETTING, z0),
                    (r2_props::VIGNETTE_GUEST_WATER, z1),
                ] {
                    output.interior_imports.push(ImportedFixture {
                        path,
                        pose: Transform::from_translation(to_world(Vec3::new(
                            cx,
                            grounded_prop_y(0.79, path),
                            tz,
                        )))
                        .with_rotation(frot),
                    });
                }
            }
            ModulePainterKind::LinenDiningRounds => {
                let x_a = w * 0.58;
                let x_b = (w - 2.45).max(w * 0.76);
                let z_a = 5.15;
                let z_b = (d - 2.45).max(7.25);
                for (path, tx, tz) in [
                    (r2_props::VIGNETTE_LIVING_GREENERY, x_a, z_a + 0.24),
                    (r2_props::VIGNETTE_SERVICE_CARAFE, x_b, z_b + 0.24),
                ] {
                    output.interior_imports.push(ImportedFixture {
                        path,
                        pose: Transform::from_translation(to_world(Vec3::new(
                            tx,
                            grounded_prop_y(0.78, path),
                            tz,
                        )))
                        .with_rotation(frot),
                    });
                }
            }
            ModulePainterKind::VipLoungeBooths => {
                let cx = w - 2.65;
                let cz = 5.45;
                let path = r2_props::VIGNETTE_GUEST_WATER;
                output.interior_imports.push(ImportedFixture {
                    path,
                    pose: Transform::from_translation(to_world(Vec3::new(
                        cx,
                        grounded_prop_y(0.70, path),
                        cz,
                    )))
                    .with_rotation(frot),
                });
            }
            _ => {}
        }
    }

    let gain = if evening { 1.48 } else { 1.0 } * theme.light_warmth;
    output.interior_lights.extend([
        work_block::office::Light {
            position: to_world(Vec3::new(w * 0.48, 2.35, 2.65)),
            lumens: 3_500.0 * gain,
            range: 13.5,
        },
        work_block::office::Light {
            position: to_world(Vec3::new(2.75, 2.25, d * 0.62)),
            lumens: 2_900.0 * gain,
            range: 11.5,
        },
        work_block::office::Light {
            position: to_world(Vec3::new(w * 0.68, 2.25, d * 0.62)),
            lumens: 3_000.0 * gain,
            range: 12.0,
        },
    ]);
    output
}

/// Emit open-air mobile variants (e.g. `dining.food_truck`) directly into the chunk foundation.
pub(super) fn emit_chunk_open_variants(
    batch: &mut Batch,
    world: &Sandbox,
    region: &RegionalWorld,
    coord: ChunkCoord,
) {
    let reg = core_variant_registry();
    let origin = ground(coord.origin());
    let minute = world.world_clock().minute_of_day;
    for site in region.modular_variants() {
        if !site.is_open_air || site.min.chunk() != coord {
            continue;
        }
        let (Some(tier), Some(theme)) = (
            reg.tier(&site.variant.tier_id),
            reg.theme(&site.variant.theme_id),
        ) else {
            continue;
        };
        let base = ground(site.min) - origin + Vec3::new(-0.5, FLOOR, -0.5);
        let facing = site.facing % 4;
        let world_w = (site.max.x - site.min.x) as f32;
        let world_d = (site.max.y - site.min.y) as f32;
        let (w, d) = if facing % 2 == 1 {
            (world_d, world_w)
        } else {
            (world_w, world_d)
        };
        let is_open = !tier.is_mobile || tier.is_open_at(minute);
        build_mobile_food_truck_plaza(batch, base, w, d, facing, tier, theme, is_open);
    }
}

#[allow(clippy::too_many_arguments)]
fn build_mobile_food_truck_plaza(
    mesh: &mut Batch,
    base: Vec3,
    w: f32,
    d: f32,
    facing: u8,
    _tier: &TierSpec,
    theme: &ThemeSpec,
    is_open: bool,
) {
    let mut p = Pen {
        mesh,
        base,
        wall_hint: theme.palette.wall_surface,
        facing,
        local_w: w,
        local_d: d,
    };
    let pad = color([0.79, 0.76, 0.70], 1.0);
    let curb = color([0.63, 0.61, 0.57], 1.0);
    let body = rgb(theme.palette.wall_primary);
    let trim = rgb(theme.palette.wall_trim);
    let accent = rgb(theme.palette.accent);
    let aw_a = rgb(theme.palette.awning_a);
    let aw_b = rgb(theme.palette.awning_b);
    let sign_bg = rgb(theme.palette.sign_bg);
    let sign_ink = rgb(theme.palette.sign_ink);
    let glow = rgb(theme.palette.window_glow);
    let steel = color([0.74, 0.77, 0.80], 1.0);
    let tire = color([0.13, 0.14, 0.15], 1.0);
    let cedar = color([0.62, 0.42, 0.25], 1.0);

    // Flagstone street-food court apron + perimeter bollards & warm overhead string lights.
    p.rect(-0.45, w + 0.45, -FLOOR, 0.12, -0.45, d + 0.45, curb);
    p.up_quad(
        -0.18,
        w + 0.18,
        0.13,
        -0.18,
        d + 0.18,
        pad,
        Surface::FrontageBroomConcrete,
    );
    for &(px, pz) in &[
        (0.55_f32, 0.55),
        (w - 0.55, 0.55),
        (0.55, d - 0.55),
        (w - 0.55, d - 0.55),
    ] {
        p.rect(px - 0.06, px + 0.06, 0.12, 3.65, pz - 0.06, pz + 0.06, tire);
    }
    // Taut overhead festoon support cables linking all 4 black poles and both bulb rows.
    p.rect(0.55, w - 0.55, 3.60, 3.64, d - 0.57, d - 0.53, tire);
    p.rect(0.55, w - 0.55, 3.60, 3.64, 5.02, 5.06, tire);
    p.rect(0.53, 0.57, 3.60, 3.64, 0.55, d - 0.55, tire);
    p.rect(w - 0.57, w - 0.53, 3.60, 3.64, 0.55, d - 0.55, tire);
    let bulb_col = if is_open {
        glow
    } else {
        color([0.23, 0.24, 0.27], 1.0)
    };
    for bi in 0..9 {
        let bx = 1.15 + bi as f32 * ((w - 2.3) / 8.0);
        p.rect(
            bx - 0.09,
            bx + 0.09,
            3.45,
            3.61,
            d - 0.64,
            d - 0.46,
            bulb_col,
        );
        p.rect(bx - 0.09, bx + 0.09, 3.45, 3.61, 4.95, 5.13, bulb_col);
    }

    // Custom step-van food truck parked across the north side (`x = 1.9..9.3, z = 1.6..4.1`).
    let (tx0, tx1, tz0, tz1) = (1.9_f32, 9.3, 1.6, 4.1);
    for &wx in &[3.25_f32, 7.65] {
        for &wz in &[tz0 + 0.12, tz1 - 0.12] {
            p.rect(wx - 0.46, wx + 0.46, 0.12, 0.96, wz - 0.18, wz + 0.18, tire);
            p.rect(
                wx - 0.23,
                wx + 0.23,
                0.34,
                0.74,
                wz - 0.21,
                wz + 0.21,
                steel,
            );
        }
    }
    // Main kitchen box body + bold racing stripes & stainless bumper.
    p.rect(tx0, 7.55, 0.58, 3.18, tz0, tz1, body);
    p.rect(tx0 - 0.03, 9.32, 0.58, 1.32, tz0 - 0.02, tz1 + 0.02, trim);
    p.rect(tx0 - 0.04, 9.33, 1.32, 1.48, tz0 - 0.03, tz1 + 0.03, accent);
    p.rect(
        tx0 - 0.18,
        tx0 + 0.04,
        0.56,
        0.78,
        tz0 - 0.04,
        tz1 + 0.04,
        steel,
    );
    p.rect(
        tx1 - 0.04,
        tx1 + 0.20,
        0.56,
        0.78,
        tz0 - 0.04,
        tz1 + 0.04,
        steel,
    );
    // Forward driver cab + sky-tinted windshield & headlights.
    p.rect(7.55, tx1, 0.58, 2.78, tz0 + 0.04, tz1 - 0.04, body);
    p.rect(
        9.18,
        9.36,
        1.56,
        2.52,
        tz0 + 0.24,
        tz1 - 0.24,
        color([0.44, 0.64, 0.74], 0.92),
    );
    p.rect(
        7.85,
        8.98,
        1.58,
        2.48,
        tz1 - 0.06,
        tz1 + 0.04,
        color([0.44, 0.64, 0.74], 0.92),
    );
    p.rect(9.26, 9.40, 0.96, 1.20, tz0 + 0.26, tz0 + 0.64, glow);
    p.rect(9.26, 9.40, 0.96, 1.20, tz1 - 0.64, tz1 - 0.26, glow);
    if is_open {
        // Glowing south order hatch revealing twin vertical golden-brown shawarma rotisserie spits.
        p.rect(
            2.55,
            6.75,
            1.52,
            2.66,
            tz1 - 0.55,
            tz1 + 0.03,
            color([0.22, 0.17, 0.13], 1.0),
        );
        p.rect(2.65, 6.65, 2.50, 2.62, tz1 - 0.40, tz1 - 0.04, glow);
        for &sx in &[3.55_f32, 4.35] {
            p.rect(
                sx - 0.22,
                sx + 0.22,
                1.62,
                2.38,
                tz1 - 0.44,
                tz1 - 0.14,
                color([0.66, 0.36, 0.14], 1.0),
            );
            p.rect(
                sx - 0.04,
                sx + 0.04,
                1.55,
                2.48,
                tz1 - 0.33,
                tz1 - 0.25,
                steel,
            );
        }
        p.rect(5.15, 6.45, 1.62, 1.92, tz1 - 0.36, tz1 - 0.06, steel);
        p.rect(2.42, 6.88, 1.44, 1.53, tz1, tz1 + 0.52, steel);
        // Upward-hinged striped serving canopy awning flap.
        let stripes = 10usize;
        let sw = 4.4 / stripes as f32;
        for i in 0..stripes {
            let sx = 2.45 + i as f32 * sw;
            let col = if i.is_multiple_of(2) { aw_a } else { aw_b };
            p.quad_ccw(
                [
                    Vec3::new(sx, 2.95, tz1 + 1.42),
                    Vec3::new(sx + sw, 2.95, tz1 + 1.42),
                    Vec3::new(sx + sw, 2.68, tz1),
                    Vec3::new(sx, 2.68, tz1),
                ],
                col,
                Surface::Concrete,
            );
        }
    } else {
        // Off-hours closed state (`v9c`): corrugated steel roller shutter latched flush down &
        // folded serving rail (mobile unit parked overnight / pre-service).
        let shutter = color([0.36, 0.39, 0.43], 1.0);
        let rib = color([0.25, 0.28, 0.32], 1.0);
        p.rect(2.45, 6.85, 1.48, 2.74, tz1 - 0.02, tz1 + 0.09, shutter);
        for ri in 0..6 {
            let ry = 1.62 + ri as f32 * 0.18;
            p.rect(2.48, 6.82, ry, ry + 0.04, tz1 + 0.08, tz1 + 0.12, rib);
        }
        p.rect(2.44, 6.86, 1.40, 1.50, tz1 + 0.02, tz1 + 0.14, tire);
        p.rect(4.25, 5.05, 1.50, 1.62, tz1 + 0.11, tz1 + 0.18, steel);
    }
    // Bold rooftop billboard crest (illuminated during active open hours, matte off-hours).
    let board_bg = if is_open {
        sign_bg
    } else {
        scale_tint(sign_bg, 0.55)
    };
    let board_ink = if is_open {
        sign_ink
    } else {
        scale_tint(sign_ink, 0.45)
    };
    p.rect(2.25, 7.15, 3.18, 4.02, tz1 - 0.26, tz1 - 0.04, board_bg);
    p.rect(2.38, 7.02, 3.29, 3.91, tz1 - 0.05, tz1 + 0.01, board_ink);
    p.rect(2.48, 6.92, 3.38, 3.82, tz1 - 0.02, tz1 + 0.03, board_bg);
    for gi in 0..7 {
        let gx = 2.86 + gi as f32 * 0.54;
        p.rect(gx, gx + 0.32, 3.54, 3.68, tz1 + 0.02, tz1 + 0.06, board_ink);
    }
    p.rect(3.45, 4.65, 3.18, 3.55, tz0 + 0.45, tz0 + 1.45, steel);
    // Side chalkboard A-frame menu deployed only during active service hours.
    if is_open {
        p.rect(9.85, 10.65, 0.12, 1.18, 4.15, 4.42, tire);
        p.rect(9.94, 10.56, 0.36, 1.08, 4.40, 4.45, sign_bg);
        p.rect(10.04, 10.46, 0.84, 0.91, 4.44, 4.47, sign_ink);
        p.rect(10.04, 10.38, 0.66, 0.72, 4.44, 4.47, body);
    }
    for &px in &[2.45_f32, 9.25] {
        let pz = 6.65;
        p.rect(
            px - 1.15,
            px + 1.15,
            0.72,
            0.79,
            pz - 0.44,
            pz + 0.44,
            cedar,
        );
        p.rect(px - 1.15, px + 1.15, 0.44, 0.50, pz - 0.88, pz - 0.56, aw_a);
        p.rect(px - 1.15, px + 1.15, 0.44, 0.50, pz + 0.56, pz + 0.88, aw_a);
        p.rect(px - 0.82, px - 0.72, 0.12, 0.73, pz - 0.78, pz + 0.78, tire);
        p.rect(px + 0.72, px + 0.82, 0.12, 0.73, pz - 0.78, pz + 0.78, tire);
    }
    p.planter(1.05, 0.12, 3.15, 0.30, 1.48, accent);
    p.planter(10.95, 0.12, 3.15, 0.30, 1.48, accent);
}

#[allow(clippy::too_many_arguments)]
fn build_exterior_shell(
    mesh: &mut Batch,
    base: Vec3,
    w: f32,
    d: f32,
    facing: u8,
    storeys: u8,
    tier: &TierSpec,
    theme: &ThemeSpec,
) {
    let mut p = Pen {
        mesh,
        base,
        wall_hint: theme.palette.wall_surface,
        facing,
        local_w: w,
        local_d: d,
    };
    let wall = rgb(theme.palette.wall_primary);
    let trim = rgb(theme.palette.wall_trim);
    let roof = rgb(theme.palette.roof);
    let accent = rgb(theme.palette.accent);
    let glow = rgb(theme.palette.window_glow);
    let stone = color([0.74, 0.72, 0.68], 1.0);
    let st = f32::from(storeys.max(1));

    match tier.shell {
        ShellKind::MobileChassis | ShellKind::KioskPavilion => {
            build_mobile_food_truck_plaza(mesh, base, w, d, facing, tier, theme, true);
        }
        ShellKind::FlatStorefront => {
            let h = 4.1 + (st - 1.0) * 3.35;
            p.rect(-0.55, w + 0.55, -FLOOR, 0.16, -0.55, d + 2.05, stone);
            p.rect(0.0, w, 0.16, h, 0.0, d, wall);
            // Vertical architectural trim pilasters framing facade.
            let fins = (w / 3.8).round().clamp(3.0, 6.0) as usize;
            for i in 0..=fins {
                let fx = i as f32 * (w / fins as f32);
                p.rect(
                    fx - 0.13,
                    fx + 0.13,
                    0.16,
                    h + 0.22,
                    d - 0.04,
                    d + 0.14,
                    trim,
                );
            }
            // Recessed dark flat roof membrane inside thin 4-sided perimeter parapet coping.
            p.rect(0.24, w - 0.24, h - 0.04, h + 0.14, 0.24, d - 0.24, roof);
            p.rect(-0.14, w + 0.14, h - 0.12, h + 0.28, -0.14, 0.26, trim);
            p.rect(
                -0.14,
                w + 0.14,
                h - 0.12,
                h + 0.28,
                d - 0.26,
                d + 0.14,
                trim,
            );
            p.rect(-0.14, 0.26, h - 0.12, h + 0.28, 0.26, d - 0.26, trim);
            p.rect(w - 0.26, w + 0.14, h - 0.12, h + 0.28, 0.26, d - 0.26, trim);
            p.rect(0.0, w, h + 0.24, h + 0.34, d + 0.10, d + 0.19, accent);
            p.front_windows_and_door(w, d, 0.96, 2.74, theme);
            for s in 1..storeys {
                p.upper_window_band(w, d, 4.0 + f32::from(s - 1) * 3.35, theme);
            }
            p.fascia_sign(w, d, 2.94, theme);
            p.awning(w, d, 2.86, theme);
            p.rect(
                2.2,
                4.4,
                h + 0.08,
                h + 0.92,
                2.4,
                4.1,
                color([0.48, 0.50, 0.53], 1.0),
            );
        }
        ShellKind::HippedCottage => {
            let h = 3.95 + (st - 1.0) * 3.20;
            p.rect(-0.55, w + 0.55, -FLOOR, 0.16, -0.55, d + 2.35, stone);
            p.rect(0.0, w, 0.16, h, 0.0, d, wall);
            p.rect(-0.04, w + 0.04, 0.16, 0.92, -0.04, d + 0.04, trim);
            p.front_windows_and_door(w, d, 0.94, 2.74, theme);
            for &(wz0, wz1) in &[(1.25_f32, d * 0.46), (d * 0.54, d - 1.25)] {
                p.rect(w - 0.01, w + 0.08, 0.96, 2.70, wz0, wz1, glow);
                p.rect(w, w + 0.13, 0.88, 0.98, wz0 - 0.08, wz1 + 0.08, trim);
            }
            for s in 1..storeys {
                p.upper_window_band(w, d, 3.85 + f32::from(s - 1) * 3.20, theme);
            }
            p.fascia_sign(w, d, 2.90, theme);
            p.awning(w, d, 2.82, theme);
            p.hipped_roof(
                -0.52,
                w + 0.52,
                -0.52,
                d + 0.52,
                h,
                h + 2.25,
                3.1,
                roof,
                trim,
            );
            p.rect(2.15, 3.05, h + 0.65, h + 2.95, 2.15, 3.05, accent);
            p.rect(2.05, 3.15, h + 2.95, h + 3.12, 2.05, 3.15, stone);
            // Outdoor sidewalk bistro tables on front patio apron.
            for &tx in &[2.15_f32, 4.35, w - 4.35, w - 2.15] {
                let tz = d + 1.32;
                p.rect(
                    tx - 0.04,
                    tx + 0.04,
                    0.16,
                    0.74,
                    tz - 0.04,
                    tz + 0.04,
                    color([0.16, 0.16, 0.18], 1.0),
                );
                p.rect(
                    tx - 0.40,
                    tx + 0.40,
                    0.74,
                    0.79,
                    tz - 0.40,
                    tz + 0.40,
                    color([0.94, 0.92, 0.88], 1.0),
                );
                p.chair(
                    tx - 0.64,
                    0.16,
                    tz,
                    std::f32::consts::FRAC_PI_2,
                    trim,
                    accent,
                );
                p.chair(
                    tx + 0.64,
                    0.16,
                    tz,
                    -std::f32::consts::FRAC_PI_2,
                    trim,
                    accent,
                );
            }
        }
        ShellKind::GabledBrick => {
            let h = 4.20 + (st - 1.0) * 3.20;
            p.rect(-0.55, w + 0.55, -FLOOR, 0.18, -0.55, d + 2.25, stone);
            p.rect(0.0, w, 0.18, h, 0.0, d, wall);
            p.rect(-0.05, w + 0.05, 0.18, 2.95, d - 0.04, d + 0.07, trim);
            p.front_windows_and_door(w, d, 1.02, 2.68, theme);
            for s in 1..storeys {
                p.upper_window_band(w, d, 4.05 + f32::from(s - 1) * 3.20, theme);
            }
            for &(wz0, wz1) in &[(1.35_f32, d * 0.46), (d * 0.54, d - 1.35)] {
                p.rect(w - 0.01, w + 0.09, 1.02, 2.68, wz0, wz1, glow);
            }
            p.fascia_sign(w, d, 2.96, theme);
            p.awning(w, d, 2.80, theme);
            p.gabled_roof(
                -0.52,
                w + 0.52,
                -0.52,
                d + 0.52,
                h,
                h + 2.55,
                roof,
                wall,
                trim,
            );
            p.rect(
                1.3,
                2.2,
                h + 0.45,
                h + 3.0,
                d * 0.45,
                d * 0.55,
                scale_tint(wall, 0.86),
            );
            p.rect(
                w - 2.2,
                w - 1.3,
                h + 0.45,
                h + 3.0,
                d * 0.45,
                d * 0.55,
                scale_tint(wall, 0.86),
            );
        }
        ShellKind::MotorLodgeGallery => {
            // Iconic 2-storey mid-century roadside motor lodge with open exterior balcony gallery & pylon sign.
            let h = 6.65_f32;
            p.rect(
                -0.65,
                w + 1.85,
                -FLOOR,
                0.16,
                -0.55,
                d + 4.15,
                color([0.34, 0.36, 0.38], 1.0),
            );
            p.rect(-0.45, w + 0.45, 0.16, 0.24, -0.45, d + 1.55, stone);
            // Striped drive-up parking bays across the asphalt forecourt.
            for bi in 0..=5 {
                let bx = 0.6 + bi as f32 * ((w - 1.2) / 5.0);
                p.rect(
                    bx - 0.06,
                    bx + 0.06,
                    0.17,
                    0.19,
                    d + 1.65,
                    d + 3.95,
                    color([0.92, 0.88, 0.64], 1.0),
                );
            }
            p.rect(0.0, w, 0.24, h, 0.0, d - 1.45, wall);
            // Cantilevered upper open exterior walkway deck & roof overhang + vertical turquoise posts.
            p.rect(0.0, w, 3.28, 3.52, d - 1.45, d + 0.35, stone);
            p.rect(0.0, w, 4.28, 4.40, d + 0.25, d + 0.36, trim);
            p.rect(-0.28, w + 0.28, h, h + 0.46, -0.28, d + 0.82, trim);
            p.rect(0.15, w - 0.15, h + 0.42, h + 0.52, 0.15, d + 0.55, roof);
            // 5 guest-room bays across both floors with coral-accent numbered doors & picture windows.
            let rooms = 5usize;
            let rw = (w - 2.2) / rooms as f32;
            for ri in 0..rooms {
                let rx = 0.4 + ri as f32 * rw;
                p.rect(rx, rx + 0.14, 0.24, h, d + 0.18, d + 0.32, trim);
                for &fy in &[0.24_f32, 3.52] {
                    p.rect(
                        rx + 0.42,
                        rx + 1.28,
                        fy,
                        fy + 2.18,
                        d - 1.48,
                        d - 1.38,
                        accent,
                    );
                    p.rect(
                        rx + 1.56,
                        rx + rw - 0.34,
                        fy + 0.78,
                        fy + 2.14,
                        d - 1.48,
                        d - 1.38,
                        glow,
                    );
                }
            }
            // Exterior end metal staircase connecting courtyard up to second-floor gallery.
            for step in 0..10 {
                let sy = 0.32 + step as f32 * 0.32;
                let sx = w - 1.75 + step as f32 * 0.16;
                p.rect(
                    sx,
                    sx + 0.22,
                    sy,
                    sy + 0.09,
                    d - 1.28,
                    d - 0.08,
                    color([0.22, 0.24, 0.27], 1.0),
                );
            }
            // Retro angled freestanding roadside neon motel pylon sign on the SE corner.
            let px = w + 0.95;
            let pz = d + 1.15;
            p.rect(
                px - 0.14,
                px + 0.14,
                0.16,
                8.65,
                pz - 0.14,
                pz + 0.14,
                stone,
            );
            p.rect(
                px - 0.24,
                px + 0.24,
                5.45,
                8.25,
                pz - 1.45,
                pz + 1.45,
                rgb(theme.palette.sign_bg),
            );
            p.rect(
                px - 0.29,
                px + 0.29,
                5.65,
                8.05,
                pz - 1.28,
                pz + 1.28,
                accent,
            );
            p.rect(
                px - 0.33,
                px + 0.33,
                6.05,
                7.65,
                pz - 1.10,
                pz + 1.10,
                rgb(theme.palette.sign_bg),
            );
            p.rect(
                px - 0.36,
                px + 0.36,
                6.62,
                7.04,
                pz - 0.88,
                pz + 0.88,
                rgb(theme.palette.sign_ink),
            );
        }
        ShellKind::MansionVilla => {
            let h = 4.25 + (st - 1.0) * 3.45;
            p.rect(-0.75, w + 0.75, -FLOOR, 0.24, -0.75, d + 3.65, stone);
            p.rect(0.0, w, 0.24, h, 0.0, d, wall);
            // Classical rusticated base band, corner quoins & dentil parapet cornice.
            p.rect(
                -0.08,
                w + 0.08,
                0.24,
                0.96,
                -0.08,
                d + 0.08,
                scale_tint(wall, 0.86),
            );
            for qi in 0..((h / 0.75) as usize) {
                let qy = 0.32 + qi as f32 * 0.75;
                let qw = if qi.is_multiple_of(2) { 0.56 } else { 0.36 };
                for &qx in &[0.0_f32, w - qw] {
                    p.rect(
                        qx - 0.06,
                        qx + qw + 0.06,
                        qy,
                        qy + 0.54,
                        d - 0.06,
                        d + 0.11,
                        scale_tint(wall, 1.06),
                    );
                }
            }
            p.rect(
                -0.24,
                w + 0.24,
                h - 0.14,
                h + 0.34,
                -0.24,
                d + 0.24,
                scale_tint(wall, 1.05),
            );
            p.rect(
                -0.18,
                w + 0.18,
                h + 0.34,
                h + 0.72,
                d - 0.10,
                d + 0.18,
                accent,
            );
            p.front_windows_and_door(w, d, 1.02, 2.98, theme);
            for s in 1..storeys {
                p.upper_window_band(w, d, 4.15 + f32::from(s - 1) * 3.45, theme);
            }
            p.fascia_sign(w, d, 3.16, theme);
            p.awning(w, d, 3.05, theme);
            p.hipped_roof(
                -0.48,
                w + 0.48,
                -0.48,
                d + 0.48,
                h + 0.24,
                h + 3.15,
                3.4,
                roof,
                trim,
            );
            // Three classical pitched roof dormers across the front slope.
            for &dx in &[w * 0.26, w * 0.50, w * 0.74] {
                p.rect(
                    dx - 0.68,
                    dx + 0.68,
                    h + 0.75,
                    h + 2.08,
                    d - 2.15,
                    d - 0.52,
                    wall,
                );
                p.rect(
                    dx - 0.42,
                    dx + 0.42,
                    h + 1.02,
                    h + 1.84,
                    d - 0.54,
                    d - 0.46,
                    glow,
                );
                p.rect(
                    dx - 0.80,
                    dx + 0.80,
                    h + 2.06,
                    h + 2.28,
                    d - 2.25,
                    d - 0.38,
                    trim,
                );
            }
            for &cx in &[2.6_f32, w - 3.55] {
                p.rect(cx, cx + 0.95, h + 1.1, h + 3.85, d * 0.44, d * 0.56, stone);
            }
            p.planter(1.45, 0.24, d + 1.45, 0.38, 1.85, scale_tint(wall, 0.85));
            p.planter(w - 1.45, 0.24, d + 1.45, 0.38, 1.85, scale_tint(wall, 0.85));
        }
        ShellKind::CourtyardResort => {
            let h = 6.95_f32;
            p.rect(
                -0.75,
                w + 0.75,
                -FLOOR,
                0.18,
                -0.75,
                d + 1.25,
                color([0.89, 0.85, 0.77], 1.0),
            );
            // U-shaped 2-storey whitewashed coastal resort wings wrapping a south pool courtyard.
            p.rect(0.0, w, 0.18, h, 0.0, 6.4, wall);
            p.rect(0.0, 5.2, 0.18, h, 6.0, d, wall);
            p.rect(w - 5.2, w, 0.18, h, 6.0, d, wall);
            p.hipped_roof(-0.45, w + 0.45, -0.45, 6.85, h, h + 2.15, 2.8, roof, trim);
            p.hipped_roof(-0.45, 5.65, 5.65, d + 0.45, h, h + 1.75, 1.9, roof, trim);
            p.hipped_roof(
                w - 5.65,
                w + 0.45,
                5.65,
                d + 0.45,
                h,
                h + 1.75,
                1.9,
                roof,
                trim,
            );
            p.front_windows_and_door(w, 6.4, 0.96, 2.68, theme);
            p.upper_window_band(w, 6.4, 3.65, theme);
            // Gleaming turquoise rectangular swimming pool centered inside the sunny front terrace.
            let (px0, px1, pz0, pz1) = (6.65_f32, w - 6.65, 8.2, d - 1.35);
            // Hollow 4-edge limestone coping frame so the recessed turquoise Surface::Water basin is fully exposed.
            p.rect(px0 - 0.38, px1 + 0.38, 0.18, 0.36, pz0 - 0.38, pz0, stone);
            p.rect(px0 - 0.38, px1 + 0.38, 0.18, 0.36, pz1, pz1 + 0.38, stone);
            p.rect(px0 - 0.38, px0, 0.18, 0.36, pz0, pz1, stone);
            p.rect(px1, px1 + 0.38, 0.18, 0.36, pz0, pz1, stone);
            p.up_quad(
                px0,
                px1,
                0.21,
                pz0,
                pz1,
                color([0.05, 0.58, 0.70], 1.0),
                Surface::Concrete,
            );
            // Shallow sun-shelf steps + crisp aqua lane tile stripes + chrome entry ladder.
            p.rect(
                px0,
                px0 + 1.15,
                0.21,
                0.29,
                pz0,
                pz1,
                color([0.36, 0.84, 0.90], 1.0),
            );
            for li in 1..=2 {
                let lz = pz0 + (pz1 - pz0) * (li as f32 / 3.0);
                p.rect(
                    px0 + 1.4,
                    px1 - 0.7,
                    0.215,
                    0.23,
                    lz - 0.08,
                    lz + 0.08,
                    color([0.02, 0.34, 0.46], 1.0),
                );
            }
            let chrome = color([0.86, 0.90, 0.94], 1.0);
            for &rz in &[pz0 + 0.85, pz0 + 1.38] {
                p.rect(
                    px1 - 0.16,
                    px1 + 0.18,
                    0.30,
                    0.96,
                    rz - 0.03,
                    rz + 0.03,
                    chrome,
                );
            }
            p.up_quad(
                px0,
                px1,
                0.33,
                pz0,
                pz1,
                color([0.16, 0.88, 0.94], 0.90),
                Surface::PoolWater,
            );
            for &lx in &[px0 + 1.1, px0 + 3.2, px1 - 3.2, px1 - 1.1] {
                p.rect(
                    lx - 0.42,
                    lx + 0.42,
                    0.22,
                    0.44,
                    6.85,
                    7.75,
                    rgb(theme.palette.awning_a),
                );
                p.rect(
                    lx - 0.42,
                    lx + 0.42,
                    0.24,
                    0.47,
                    6.88,
                    7.18,
                    rgb(theme.palette.awning_b),
                );
            }
            p.planter(5.85, 0.18, d - 0.85, 0.40, 2.45, stone);
            p.planter(w - 5.85, 0.18, d - 0.85, 0.40, 2.45, stone);
        }
        ShellKind::SetbackTower => {
            // Monumental stepped luxury skyscraper hotel: podium -> curtain-wall shaft -> setback crown.
            let h_pod = 6.8_f32;
            let shaft_levels = storeys.saturating_sub(4).max(3);
            let h_shaft = h_pod + f32::from(shaft_levels) * 3.1;
            let h_top = h_shaft + 6.4;
            p.rect(-0.85, w + 0.85, -FLOOR, 0.22, -0.85, d + 2.85, stone);
            // 2-storey colonnaded travertine & brass podium base.
            p.rect(0.0, w, 0.22, h_pod, 0.0, d, wall);
            p.rect(
                -0.18,
                w + 0.18,
                h_pod - 0.22,
                h_pod + 0.32,
                -0.18,
                d + 0.18,
                accent,
            );
            p.front_windows_and_door(w, d, 0.82, 3.18, theme);
            p.upper_window_band(w, d, 3.65, theme);
            p.fascia_sign(w, d, 3.30, theme);
            p.awning(w, d, 3.12, theme);
            // Main recessed glass-and-limestone mid-rise tower shaft with 4-sided Surface::FacadeGlass.
            let ins1 = 1.85_f32;
            let shaft_core = scale_tint(wall, 0.72);
            let curtain_glass = color([0.20, 0.33, 0.40], 0.96);
            p.rect(ins1, w - ins1, h_pod, h_shaft, ins1, d - ins1, shaft_core);
            p.facade_glass_south(
                ins1 + 0.18,
                w - ins1 - 0.18,
                h_pod + 0.24,
                h_shaft - 0.18,
                d - ins1 + 0.04,
                curtain_glass,
            );
            p.facade_glass_south(
                ins1 + 0.18,
                w - ins1 - 0.18,
                h_pod + 0.24,
                h_shaft - 0.18,
                ins1 - 0.04,
                curtain_glass,
            );
            p.facade_glass_east(
                w - ins1 + 0.04,
                h_pod + 0.24,
                h_shaft - 0.18,
                ins1 + 0.18,
                d - ins1 - 0.18,
                curtain_glass,
            );
            p.facade_glass_east(
                ins1 - 0.04,
                h_pod + 0.24,
                h_shaft - 0.18,
                ins1 + 0.18,
                d - ins1 - 0.18,
                curtain_glass,
            );
            let piers = 5usize;
            for i in 0..=piers {
                let px = ins1 + i as f32 * ((w - 2.0 * ins1) / piers as f32);
                let pz = ins1 + i as f32 * ((d - 2.0 * ins1) / piers as f32);
                p.rect(
                    px - 0.24,
                    px + 0.24,
                    h_pod,
                    h_shaft + 0.35,
                    d - ins1 - 0.16,
                    d - ins1 + 0.16,
                    wall,
                );
                p.rect(
                    px - 0.24,
                    px + 0.24,
                    h_pod,
                    h_shaft + 0.35,
                    ins1 - 0.16,
                    ins1 + 0.16,
                    wall,
                );
                p.rect(
                    w - ins1 - 0.16,
                    w - ins1 + 0.16,
                    h_pod,
                    h_shaft + 0.35,
                    pz - 0.24,
                    pz + 0.24,
                    wall,
                );
                p.rect(
                    ins1 - 0.16,
                    ins1 + 0.16,
                    h_pod,
                    h_shaft + 0.35,
                    pz - 0.24,
                    pz + 0.24,
                    wall,
                );
            }
            for lv in 0..=shaft_levels {
                let sy = h_pod + f32::from(lv) * 3.1;
                p.rect(
                    ins1 - 0.14,
                    w - ins1 + 0.14,
                    sy - 0.18,
                    sy + 0.24,
                    ins1 - 0.14,
                    d - ins1 + 0.14,
                    trim,
                );
            }
            // Landscaped setback terrace botanical shrubs + mullioned setback crown.
            let hedge = color([0.22, 0.45, 0.25], 1.0);
            for hi in 0..4 {
                let hx = 1.45 + hi as f32 * ((w - 2.90) / 3.0);
                super::civic::emit_botanical_shrub(
                    p.mesh,
                    p.base + Vec3::new(hx, h_pod + 0.32, d - 0.85),
                    0.52,
                    0.64,
                    hedge,
                    Lod::Mid,
                    0x5E7B_AC00 + hi as u64,
                );
            }
            let ins2 = 3.65_f32;
            p.rect(ins2, w - ins2, h_shaft, h_top, ins2, d - ins2, wall);
            p.facade_glass_south(
                ins2 + 0.22,
                w - ins2 - 0.22,
                h_shaft + 0.28,
                h_top - 0.32,
                d - ins2 + 0.04,
                curtain_glass,
            );
            p.facade_glass_south(
                ins2 + 0.22,
                w - ins2 - 0.22,
                h_shaft + 0.28,
                h_top - 0.32,
                ins2 - 0.04,
                curtain_glass,
            );
            p.facade_glass_east(
                w - ins2 + 0.04,
                h_shaft + 0.28,
                h_top - 0.32,
                ins2 + 0.22,
                d - ins2 - 0.22,
                curtain_glass,
            );
            p.facade_glass_east(
                ins2 - 0.04,
                h_shaft + 0.28,
                h_top - 0.32,
                ins2 + 0.22,
                d - ins2 - 0.22,
                curtain_glass,
            );
            p.rect(
                ins2 - 0.18,
                w - ins2 + 0.18,
                h_top - 0.28,
                h_top + 0.38,
                ins2 - 0.18,
                d - ins2 + 0.18,
                accent,
            );
            for i in 0..=3 {
                let px = ins2 + i as f32 * ((w - 2.0 * ins2) / 3.0);
                p.rect(
                    px - 0.26,
                    px + 0.26,
                    h_shaft,
                    h_top,
                    d - ins2 - 0.14,
                    d - ins2 + 0.16,
                    wall,
                );
            }
        }
    }
}

fn build_cutaway_interior(
    mesh: &mut Batch,
    base: Vec3,
    w: f32,
    d: f32,
    facing: u8,
    theme: &ThemeSpec,
    modules: &[&ModuleSpec],
) {
    let mut p = Pen {
        mesh,
        base,
        wall_hint: theme.palette.wall_surface,
        facing,
        local_w: w,
        local_d: d,
    };
    let ext = rgb(theme.palette.wall_primary);
    let inner = scale_tint(ext, 1.04);
    let trim = rgb(theme.palette.wall_trim);
    let accent = rgb(theme.palette.accent);
    let floor = rgb(theme.palette.floor);
    let seat = rgb(theme.palette.seat_upholstery);
    let glow = rgb(theme.palette.window_glow);
    let stone = color([0.74, 0.72, 0.68], 1.0);
    let walnut = color([0.36, 0.23, 0.14], 1.0);
    let iron = color([0.14, 0.15, 0.17], 1.0);
    let marble = color([0.93, 0.91, 0.88], 1.0);
    let poche = color([0.17, 0.18, 0.20], 1.0);
    let wt = 0.20_f32;
    let h_back = 3.38_f32;
    let h_front = 0.78_f32;
    let dx0 = w * 0.5 - 0.95;
    let dx1 = w * 0.5 + 0.95;

    // Ground slab, finished floor & poché-capped cutaway perimeter walls.
    p.rect(-0.55, w + 0.55, -FLOOR, 0.01, -0.55, d + 1.65, stone);
    p.up_quad(wt, w - wt, 0.018, wt, d - wt, floor, Surface::Terrazzo);
    p.rect(0.0, w, 0.0, h_back, 0.0, wt * 0.5, ext);
    p.rect(wt * 0.5, w - wt * 0.5, 0.0, h_back, wt * 0.5, wt, inner);
    p.rect(0.0, w, h_back, h_back + 0.06, 0.0, wt, poche);
    p.rect(0.0, wt * 0.5, 0.0, h_back, 0.0, d, ext);
    p.rect(wt * 0.5, wt, 0.0, h_back, wt * 0.5, d - wt * 0.5, inner);
    p.rect(0.0, wt, h_back, h_back + 0.06, 0.0, d, poche);
    p.rect(0.28, w - 0.28, 0.02, 1.12, 0.28, 0.34, trim);
    p.rect(0.28, 0.34, 0.02, 1.12, 0.28, d - 0.28, trim);
    for &(sx0, sx1) in &[(0.0_f32, dx0), (dx1, w)] {
        p.rect(sx0, sx1, 0.0, h_front, d - wt, d, ext);
        p.rect(sx0, sx1, h_front, h_front + 0.06, d - wt, d, poche);
    }
    p.rect(w - wt, w, 0.0, h_front, 0.0, d, ext);
    p.rect(w - wt, w, h_front, h_front + 0.06, 0.0, d, poche);

    let bar_end_x = (w - 4.1).clamp(7.8, 12.6);
    for m in modules {
        match m.painter {
            ModulePainterKind::ServingHatchTruck => {}
            ModulePainterKind::OpenGrillBar => {
                p.rect(1.3, bar_end_x, 0.92, 2.32, 0.30, 0.36, accent);
                p.rect(1.3, bar_end_x, 0.02, 0.92, 0.34, 0.98, trim);
                p.rect(1.3, bar_end_x, 0.92, 0.98, 0.32, 1.02, marble);
                for &sx in &[2.6_f32, 3.55] {
                    p.rect(
                        sx - 0.22,
                        sx + 0.22,
                        1.02,
                        1.98,
                        0.48,
                        0.84,
                        color([0.69, 0.37, 0.14], 1.0),
                    );
                    p.rect(sx - 0.04, sx + 0.04, 0.98, 2.12, 0.62, 0.70, marble);
                }
                p.rect(1.5, bar_end_x, 0.02, 0.92, 2.18, 2.86, trim);
                p.rect(1.42, bar_end_x + 0.08, 0.92, 0.99, 2.10, 2.94, marble);
                p.pendant(3.4, 2.24, 3.30, 2.52, 0.21, accent, glow);
                p.pendant(6.2, 2.24, 3.30, 2.52, 0.21, accent, glow);
            }
            ModulePainterKind::WoodFiredOvenBar => {
                // Sculptural glowing terracotta brick pizza oven dome centered behind marble expo bar.
                let ox = bar_end_x - 1.55;
                p.rect(
                    ox - 1.25,
                    ox + 1.25,
                    0.02,
                    1.04,
                    0.36,
                    1.78,
                    color([0.74, 0.66, 0.56], 1.0),
                );
                p.mesh.tapered(
                    base + Vec3::new(ox, 1.04, 1.05),
                    Vec3::new(2.25, 1.38, 1.85),
                    0.42,
                    color([0.66, 0.26, 0.17], 1.0),
                );
                p.mesh.tapered(
                    base + Vec3::new(ox, 2.36, 1.05),
                    Vec3::new(0.46, 0.98, 0.46),
                    0.78,
                    color([0.52, 0.22, 0.16], 1.0),
                );
                p.rect(
                    ox - 0.46,
                    ox + 0.46,
                    1.06,
                    1.62,
                    1.72,
                    1.88,
                    color([0.99, 0.54, 0.14], 1.0),
                );
                p.rect(ox - 0.28, ox + 0.28, 1.12, 1.48, 1.82, 1.92, glow);
                p.rect(1.35, bar_end_x, 0.02, 0.92, 2.18, 2.86, trim);
                p.rect(1.28, bar_end_x + 0.08, 0.92, 0.99, 2.10, 2.94, marble);
                for &px in &[2.8, 5.2, 7.6] {
                    p.pendant(px, 2.26, 3.30, 2.52, 0.22, accent, glow);
                }
            }
            ModulePainterKind::ChefsPassKitchen => {
                let steel = color([0.78, 0.81, 0.84], 1.0);
                p.rect(1.5, bar_end_x, 0.02, 0.94, 0.36, 1.06, steel);
                p.rect(
                    1.8,
                    bar_end_x - 0.3,
                    2.18,
                    2.98,
                    0.36,
                    1.18,
                    scale_tint(steel, 0.85),
                );
                p.rect(1.6, bar_end_x, 0.02, 0.92, 2.15, 2.88, trim);
                p.rect(1.52, bar_end_x + 0.08, 0.92, 0.99, 2.08, 2.96, marble);
                p.rect(1.9, bar_end_x - 0.3, 1.56, 1.64, 2.42, 2.62, accent);
                p.rect(2.0, bar_end_x - 0.4, 1.50, 1.56, 2.46, 2.58, glow);
            }
            ModulePainterKind::WineCellarWall => {
                p.rect(0.32, 1.02, 0.02, 3.12, 3.45, d - 1.55, walnut);
                for row in 0..5 {
                    let ry = 0.56 + row as f32 * 0.48;
                    p.rect(0.92, 1.08, ry, ry + 0.05, 3.60, d - 1.70, accent);
                    let cols = ((d - 5.6) / 0.42).round().max(5.0) as usize;
                    for ci in 0..cols {
                        let cz = 3.82 + ci as f32 * 0.42;
                        let col = if (row + ci).is_multiple_of(2) {
                            color([0.56, 0.11, 0.14], 1.0)
                        } else {
                            color([0.14, 0.42, 0.21], 1.0)
                        };
                        p.rect(0.86, 1.06, ry + 0.06, ry + 0.32, cz - 0.07, cz + 0.07, col);
                    }
                }
            }
            ModulePainterKind::BanquetteBooths => {
                for &tz in &[4.85_f32, (d - 2.35).max(6.85)] {
                    let x0 = w - 4.75;
                    p.rect(x0, x0 + 3.45, 0.02, 0.46, tz - 1.05, tz - 0.48, seat);
                    p.rect(x0, x0 + 3.45, 0.46, 1.18, tz - 1.05, tz - 0.84, seat);
                    p.rect(
                        x0 + 0.25,
                        x0 + 3.20,
                        0.72,
                        0.79,
                        tz - 0.34,
                        tz + 0.44,
                        walnut,
                    );
                    p.chair(
                        x0 + 1.0,
                        0.02,
                        tz + 0.78,
                        std::f32::consts::PI,
                        walnut,
                        seat,
                    );
                    p.chair(
                        x0 + 2.4,
                        0.02,
                        tz + 0.78,
                        std::f32::consts::PI,
                        walnut,
                        seat,
                    );
                }
            }
            ModulePainterKind::LinenDiningRounds => {
                let x_cols = [w * 0.58, (w - 2.45).max(w * 0.76)];
                let z_rows = [5.15_f32, (d - 2.45).max(7.25)];
                let linen = color([0.96, 0.95, 0.92], 1.0);
                for &tx in &x_cols {
                    for &tz in &z_rows {
                        p.rect(
                            tx - 0.62,
                            tx + 0.62,
                            0.16,
                            0.78,
                            tz - 0.62,
                            tz + 0.62,
                            linen,
                        );
                        p.rect(tx - 0.07, tx + 0.07, 0.78, 0.94, tz - 0.07, tz + 0.07, glow);
                        p.chair(
                            tx - 0.92,
                            0.02,
                            tz,
                            std::f32::consts::FRAC_PI_2,
                            walnut,
                            seat,
                        );
                        p.chair(
                            tx + 0.92,
                            0.02,
                            tz,
                            -std::f32::consts::FRAC_PI_2,
                            walnut,
                            seat,
                        );
                    }
                }
            }
            ModulePainterKind::MotelOfficeAndGallery => {
                p.rect(1.4, 8.6, 0.02, 0.98, 2.05, 2.75, trim);
                p.rect(1.32, 8.68, 0.98, 1.05, 1.98, 2.82, marble);
                // Retro numbered room-key cubby rack along north wall.
                p.rect(2.1, 7.6, 1.25, 2.65, 0.34, 0.56, walnut);
                for r in 0..4 {
                    for c in 0..10 {
                        let kx = 2.38 + c as f32 * 0.50;
                        let ky = 1.44 + r as f32 * 0.28;
                        p.rect(kx, kx + 0.34, ky, ky + 0.18, 0.54, 0.60, accent);
                    }
                }
                // Glowing retro soda & ice machines east of desk.
                p.rect(9.8, 11.1, 0.02, 2.08, 0.42, 1.22, accent);
                p.rect(9.95, 10.95, 0.92, 1.88, 1.18, 1.26, glow);
                p.rect(11.5, 12.8, 0.02, 1.96, 0.42, 1.22, trim);
            }
            ModulePainterKind::GrandReceptionAtrium => {
                p.rect(
                    2.4,
                    w - 4.8,
                    0.025,
                    0.04,
                    4.1,
                    d - 1.8,
                    scale_tint(seat, 0.9),
                );
                p.rect(2.7, w - 5.1, 0.03, 0.045, 4.4, d - 2.1, accent);
                p.rect(2.9, w - 5.3, 0.034, 0.048, 4.6, d - 2.3, seat);
                p.rect(3.2, 9.2, 0.02, 1.02, 2.15, 2.88, trim);
                p.rect(3.1, 9.3, 1.02, 1.10, 2.05, 2.98, marble);
                p.rect(3.8, 8.6, 1.25, 2.75, 0.33, 0.44, accent);
                p.rect(4.0, 8.4, 1.40, 2.60, 0.42, 0.48, trim);
                // Ornate brass hotel luggage trolley parked left of reception.
                p.rect(1.45, 2.55, 0.12, 0.26, 2.25, 2.95, seat);
                p.rect(1.52, 1.60, 0.26, 1.72, 2.56, 2.64, accent);
                p.rect(2.40, 2.48, 0.26, 1.72, 2.56, 2.64, accent);
                p.rect(1.52, 2.48, 1.66, 1.74, 2.56, 2.64, accent);
            }
            ModulePainterKind::SkyLobbyConcierge => {
                // Ribbed champagne-brass monolithic feature wall + marble island desk + crystal chandelier.
                for ri in 0..24 {
                    let rx = 2.6 + ri as f32 * 0.40;
                    p.rect(rx, rx + 0.18, 0.12, 3.24, 0.32, 0.50, accent);
                }
                p.rect(4.2, 10.6, 0.02, 1.04, 2.25, 3.18, marble);
                p.rect(4.12, 10.68, 0.08, 0.18, 3.15, 3.24, accent);
                p.rect(4.12, 10.68, 1.02, 1.11, 2.16, 3.26, trim);
                // Tiered warm crystal-gold lobby chandelier (independent of cool exterior curtain-wall tint).
                let crystal = color([1.0, 0.90, 0.62], 1.0);
                p.rect(
                    w * 0.48 - 0.04,
                    w * 0.48 + 0.04,
                    2.95,
                    3.36,
                    d * 0.50 - 0.04,
                    d * 0.50 + 0.04,
                    accent,
                );
                for tier in 0..3 {
                    let r = 1.28 - tier as f32 * 0.35;
                    let cy = 2.86 - tier as f32 * 0.22;
                    p.rect(
                        w * 0.48 - r,
                        w * 0.48 + r,
                        cy,
                        cy + 0.09,
                        d * 0.50 - r,
                        d * 0.50 + r,
                        crystal,
                    );
                }
            }
            ModulePainterKind::GrandStairAndLiftCore => {
                let lx = w - 3.65;
                for i in 0..2 {
                    let ex = lx + i as f32 * 1.48;
                    p.rect(ex, ex + 1.24, 0.02, 2.48, 0.32, 0.48, accent);
                    p.rect(
                        ex + 0.12,
                        ex + 0.60,
                        0.02,
                        2.34,
                        0.44,
                        0.52,
                        scale_tint(accent, 0.78),
                    );
                    p.rect(
                        ex + 0.64,
                        ex + 1.12,
                        0.02,
                        2.34,
                        0.44,
                        0.52,
                        scale_tint(accent, 0.78),
                    );
                    p.rect(ex + 0.36, ex + 0.88, 2.58, 2.74, 0.36, 0.50, glow);
                }
                for s in 0..7 {
                    let sy = 0.18 * (s as f32 + 1.0);
                    let sz = 1.6 + s as f32 * 0.36;
                    p.rect(w - 1.95, w - 0.36, 0.02, sy, sz, sz + 0.38, marble);
                    p.rect(w - 1.65, w - 0.66, sy, sy + 0.03, sz, sz + 0.38, seat);
                }
            }
            ModulePainterKind::DrawingRoomFireplace => {
                p.rect(0.32, 1.34, 0.02, 3.34, 5.2, 7.8, stone);
                p.rect(1.06, 1.38, 0.14, 1.18, 5.75, 7.25, iron);
                p.rect(
                    1.14,
                    1.41,
                    0.18,
                    0.58,
                    5.95,
                    7.05,
                    color([0.97, 0.46, 0.14], 1.0),
                );
                p.rect(1.20, 1.43, 0.38, 0.82, 6.18, 6.82, glow);
                p.rect(0.32, 1.54, 1.38, 1.54, 5.02, 7.98, trim);
                p.chair(2.65, 0.02, 5.65, -1.1, walnut, seat);
                p.chair(2.65, 0.02, 7.35, -2.0, walnut, seat);
            }
            ModulePainterKind::PoolCourtyardDeck => {
                let (px0, px1, pz0, pz1) = (5.2_f32, w - 4.2, 5.2, d - 1.4);
                p.rect(px0 - 0.35, px1 + 0.35, 0.02, 0.24, pz0 - 0.35, pz0, stone);
                p.rect(px0 - 0.35, px1 + 0.35, 0.02, 0.24, pz1, pz1 + 0.35, stone);
                p.rect(px0 - 0.35, px0, 0.02, 0.24, pz0, pz1, stone);
                p.rect(px1, px1 + 0.35, 0.02, 0.24, pz0, pz1, stone);
                p.up_quad(
                    px0,
                    px1,
                    0.08,
                    pz0,
                    pz1,
                    color([0.05, 0.58, 0.70], 1.0),
                    Surface::Concrete,
                );
                p.up_quad(
                    px0,
                    px1,
                    0.21,
                    pz0,
                    pz1,
                    color([0.16, 0.88, 0.94], 0.90),
                    Surface::PoolWater,
                );
            }
            ModulePainterKind::DraftAndBottleBar => {
                // Recessed luminous amber/accent mirror + 3 rows of colorful backlit bottles.
                p.rect(2.1, bar_end_x, 0.02, 1.12, 0.34, 0.92, trim);
                p.rect(2.1, bar_end_x, 1.12, 2.86, 0.34, 0.56, trim);
                p.rect(2.1, 2.4, 1.12, 2.86, 0.56, 0.90, trim);
                p.rect(bar_end_x - 0.3, bar_end_x, 1.12, 2.86, 0.56, 0.90, trim);
                p.rect(2.4, bar_end_x - 0.3, 1.14, 2.60, 0.57, 0.62, glow);
                let bcols = [
                    color([0.16, 0.56, 0.28], 1.0),
                    color([0.86, 0.48, 0.14], 1.0),
                    color([0.78, 0.18, 0.22], 1.0),
                    accent,
                ];
                let nb = (((bar_end_x - 2.9) / 0.42) as usize).clamp(6, 20);
                for sh in 0..3 {
                    let sy = 1.24 + sh as f32 * 0.43;
                    p.rect(2.4, bar_end_x - 0.3, sy, sy + 0.05, 0.62, 0.90, walnut);
                    for bi in 0..nb {
                        let bx = 2.66 + bi as f32 * 0.42;
                        p.rect(
                            bx - 0.055,
                            bx + 0.055,
                            sy + 0.05,
                            sy + 0.31,
                            0.72,
                            0.82,
                            bcols[(bi + sh) % 4],
                        );
                    }
                }
                p.rect(2.0, bar_end_x, 0.02, 1.02, 2.24, 3.02, trim);
                p.rect(1.92, bar_end_x + 0.08, 1.02, 1.10, 2.16, 3.10, walnut);
                p.rect(2.0, bar_end_x, 0.16, 0.21, 3.18, 3.24, accent);
                let stools = (((bar_end_x - 2.8) / 1.22) as usize).clamp(4, 8);
                for si in 0..stools {
                    let sx = 2.6 + si as f32 * 1.22;
                    p.rect(sx - 0.05, sx + 0.05, 0.02, 0.74, 3.55, 3.65, accent);
                    p.rect(sx - 0.20, sx + 0.20, 0.74, 0.82, 3.40, 3.80, seat);
                }
            }
            ModulePainterKind::JazzStagePiano => {
                // Elevated timber acoustic jazz bandstand with gloss-black grand piano & blue accent slats.
                p.rect(0.32, 4.45, 0.02, 0.46, 4.15, d - 1.25, walnut);
                p.rect(0.32, 4.52, 0.42, 0.48, 4.10, d - 1.20, accent);
                for si in 0..12usize {
                    let sz = 4.35 + si as f32 * 0.44;
                    if sz < d - 1.4 {
                        p.rect(
                            0.32,
                            0.46,
                            0.48,
                            3.18,
                            sz,
                            sz + 0.20,
                            if si.is_multiple_of(3) { accent } else { walnut },
                        );
                    }
                }
                // Gloss-black baby grand piano + white ivory keyboard strip + brass vocal mic stand.
                p.rect(1.05, 2.95, 0.98, 1.32, 5.15, 7.05, iron);
                p.rect(2.45, 3.18, 0.98, 1.32, 5.35, 6.75, iron);
                p.rect(2.96, 3.22, 1.12, 1.20, 5.42, 6.68, marble);
                for &(lx, lz) in &[(1.22_f32, 5.32), (1.22, 6.88), (2.92, 6.05)] {
                    p.rect(lx - 0.06, lx + 0.06, 0.46, 1.00, lz - 0.06, lz + 0.06, iron);
                }
                // Angled propped piano lid.
                p.mesh.surface_oriented_box(
                    base + Vec3::new(1.88, 1.62, 6.05),
                    Vec3::new(1.65, 0.06, 1.72),
                    Quat::from_rotation_z(0.38),
                    iron,
                    Surface::Sheet,
                );
                p.rect(3.55, 3.63, 0.46, 1.92, 7.65, 7.73, glow);
                p.rect(3.48, 3.70, 1.90, 2.04, 7.58, 7.80, marble);
            }
            ModulePainterKind::CabaretProscenium => {
                let velvet = color([0.62, 0.10, 0.15], 1.0);
                p.rect(0.32, 4.95, 0.02, 0.56, 3.85, d - 1.15, velvet);
                p.rect(4.85, 5.02, 0.52, 0.62, 3.85, d - 1.15, glow);
                for &cz in &[3.85_f32, d - 1.85] {
                    p.rect(4.25, 4.92, 0.56, 3.28, cz, cz + 0.72, velvet);
                    p.rect(4.20, 4.96, 1.65, 1.79, cz - 0.03, cz + 0.75, accent);
                }
                p.rect(4.20, 4.96, 2.94, 3.34, 3.85, d - 1.15, accent);
                for bi in 0..11 {
                    let bz = 4.12 + bi as f32 * ((d - 5.55) / 10.0);
                    p.rect(4.92, 5.01, 3.08, 3.20, bz - 0.06, bz + 0.06, glow);
                }
            }
            ModulePainterKind::DjBoothDanceFloor => {
                // Elevated DJ console + flanking speaker towers + vivid illuminated neon dance floor!
                let cyan = rgb(theme.palette.awning_b);
                let mag = accent;
                p.rect(0.45, 2.55, 0.02, 0.52, 5.25, d - 2.25, iron);
                p.rect(1.35, 2.42, 0.52, 1.56, 6.25, 9.25, iron);
                p.rect(2.38, 2.48, 0.66, 1.44, 6.40, 9.10, mag);
                p.rect(2.44, 2.51, 0.88, 1.24, 6.72, 8.78, cyan);
                for &tz in &[7.05_f32, 8.45] {
                    p.rect(1.62, 2.18, 1.56, 1.64, tz - 0.28, tz + 0.28, marble);
                }
                for &sz in &[5.15_f32, 9.55] {
                    p.rect(0.75, 1.95, 0.52, 2.86, sz, sz + 1.05, iron);
                    p.rect(1.91, 1.99, 0.82, 1.42, sz + 0.22, sz + 0.83, cyan);
                    p.rect(1.91, 1.99, 1.78, 2.38, sz + 0.22, sz + 0.83, mag);
                }
                let palette = [
                    mag,
                    cyan,
                    color([0.46, 0.20, 0.86], 1.0),
                    color([0.20, 0.34, 0.88], 1.0),
                ];
                let (fx0, fz0, cell) = (3.35_f32, 4.95, 0.96);
                for r in 0..5 {
                    for c in 0..6 {
                        let x0 = fx0 + c as f32 * cell + 0.05;
                        let z0 = fz0 + r as f32 * cell + 0.05;
                        p.rect(
                            x0,
                            x0 + cell - 0.10,
                            0.024,
                            0.048,
                            z0,
                            z0 + cell - 0.10,
                            palette[(r * 3 + c) % 4],
                        );
                    }
                }
            }
            ModulePainterKind::VipLoungeBooths => {
                for &bz in &[5.45_f32, (d - 2.65).max(8.25)] {
                    let x0 = w - 4.55;
                    let x1 = w - 0.65;
                    p.rect(x0, x1, 0.02, 0.45, bz - 1.15, bz - 0.58, seat);
                    p.rect(x1 - 0.62, x1, 0.02, 0.45, bz - 1.15, bz + 1.15, seat);
                    p.rect(x0, x1, 0.02, 0.45, bz + 0.58, bz + 1.15, seat);
                    p.rect(x1 - 0.22, x1, 0.45, 1.16, bz - 1.15, bz + 1.15, seat);
                    p.rect(x0 + 0.55, x1 - 1.05, 0.58, 0.66, bz - 0.38, bz + 0.38, iron);
                    p.rect(
                        x0 + 0.65,
                        x1 - 1.15,
                        0.65,
                        0.70,
                        bz - 0.30,
                        bz + 0.30,
                        accent,
                    );
                }
            }
            ModulePainterKind::PicnicApron | ModulePainterKind::PatioBistroSets => {}
        }
    }
}
