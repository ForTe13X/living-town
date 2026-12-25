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
        // Matches octagonal fountain rim segments placed at `ang = (i + 0.5) * TAU / 8`, whose
        // 8 interior corners sit at `theta = k * TAU / 8` with circumradius `apothem / cos(PI/8)`.
        let r_vert = apothem / (std::f32::consts::PI / 8.0).cos();
        let center = self.base + Vec3::new(cx, y, cz);
        let verts: [Vec3; 8] = std::array::from_fn(|k| {
            let a = (k as f32) * TAU / 8.0;
            self.base + Vec3::new(cx + a.sin() * r_vert, y, cz + a.cos() * r_vert)
        });
        for k in 0..4 {
            let i0 = k * 2;
            let i1 = i0 + 1;
            let i2 = (i0 + 2) % 8;
            // CCW when viewed from +Y -> exact +Y upward surface normal.
            self.mesh
                .surface_face([center, verts[i0], verts[i1], verts[i2]], tint, surface);
        }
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
    let mut pb = Builder { mesh, base };
    let limestone = color([0.84, 0.81, 0.74], 1.0);
    let curb = color([0.69, 0.67, 0.62], 1.0);
    let brick = color([0.64, 0.37, 0.28], 1.0);
    let brick_alt = color([0.56, 0.32, 0.24], 1.0);
    let cedar = color([0.64, 0.44, 0.26], 1.0);
    let steel = color([0.17, 0.19, 0.21], 1.0);
    let bronze = color([0.36, 0.30, 0.20], 1.0);
    let basin_bed = color([0.16, 0.21, 0.22], 1.0);
    // Neutral subtle mineral tint lets `Surface::PoolWater` (`water.wesl`) drive Snell Beer-Lambert
    // absorption, dual-scroll capillary ripples, caustics, and mirror Fresnel sky reflections.
    let water = color([0.88, 0.94, 0.96], 0.92);
    let spray = color([0.86, 0.92, 0.96], 0.72);
    let soil = color([0.26, 0.20, 0.14], 1.0);
    let globe = if evening {
        color([1.0, 0.91, 0.66], 1.0)
    } else {
        color([0.96, 0.95, 0.90], 1.0)
    };
    let cx = w * 0.5;
    let cz = d * 0.5;

    // Stepped limestone plaza terrace & geometric herringbone-inspired brick quadrants.
    // Top paved deck uses `Surface::ParkSetts` / `Surface::FrontageBroomConcrete` / `Surface::Terrazzo`
    // so live `ContinuumPatchyWetnessMaterial` (`patchy_wetness.wesl`) drives rain puddles,
    // Fresnel sky reflections, and pedestrian footfall ripples across the entire plaza!
    pb.rect(-0.55, w + 0.55, -FLOOR, 0.10, -0.55, d + 0.55, curb);
    pb.rect(-0.20, w + 0.20, 0.10, 0.18, -0.20, d + 0.20, limestone);
    pb.up_quad(
        -0.18,
        w + 0.18,
        0.184,
        -0.18,
        d + 0.18,
        limestone,
        Surface::ParkSetts,
    );
    for qz in [0.55_f32, cz + 1.55] {
        for qx in [0.55_f32, cx + 1.55] {
            let qw = cx - 2.10;
            for r in 0..4 {
                for c in 0..4 {
                    let tw = qw * 0.25;
                    let tx0 = qx + c as f32 * tw + 0.04;
                    let tz0 = qz + r as f32 * tw + 0.04;
                    let tint = if (r + c) % 2 == 0 { brick } else { brick_alt };
                    pb.up_quad(
                        tx0,
                        tx0 + tw - 0.08,
                        0.192,
                        tz0,
                        tz0 + tw - 0.08,
                        tint,
                        Surface::CornerClaySetts,
                    );
                }
            }
        }
    }
    // Central octagonal pale-limestone apron ring & low granite border parapet segments.
    for rot_i in 0..4 {
        let ang = rot_i as f32 * FRAC_PI_4;
        pb.mesh.surface_oriented_box(
            base + Vec3::new(cx, 0.195, cz),
            Vec3::new(7.4, 0.03, 3.2),
            Quat::from_rotation_y(ang),
            limestone,
            Surface::Terrazzo,
        );
    }
    for &(sx0, sx1) in &[(-0.15_f32, 5.45), (10.55, w + 0.15)] {
        pb.rect(sx0, sx1, 0.18, 0.42, -0.15, 0.22, curb);
        pb.rect(sx0, sx1, 0.18, 0.42, d - 0.22, d + 0.15, curb);
    }
    for &(sz0, sz1) in &[(-0.15_f32, 5.45), (10.55, d + 0.15)] {
        pb.rect(-0.15, 0.22, 0.18, 0.42, sz0, sz1, curb);
        pb.rect(w - 0.22, w + 0.15, 0.18, 0.42, sz0, sz1, curb);
    }

    // Central tiered octagonal fountain with dark basin bed & turquoise Surface::Water.
    let sides = 8usize;
    let r_mid = 2.65_f32;
    let seg_len = 2.0 * r_mid * (std::f32::consts::PI / sides as f32).tan() + 0.18;
    for i in 0..sides {
        let ang = (i as f32 + 0.5) * TAU / sides as f32;
        let px = cx + ang.sin() * r_mid;
        let pz = cz + ang.cos() * r_mid;
        let rot = Quat::from_rotation_y(ang);
        pb.mesh.surface_oriented_box(
            base + Vec3::new(px, 0.44, pz),
            Vec3::new(seg_len, 0.52, 0.34),
            rot,
            limestone,
            Surface::TowerDressedStone,
        );
        pb.mesh.surface_oriented_box(
            base + Vec3::new(px, 0.72, pz),
            Vec3::new(seg_len + 0.06, 0.08, 0.44),
            rot,
            curb,
            Surface::Terrazzo,
        );
    }
    // Exact octagonal stone basin bed & `Surface::PoolWater` (`water.wesl`) tucked cleanly inside
    // the 8-sided dressed-limestone rim (`r_mid = 2.65`, inner apothem = `2.48 m`).
    pb.octagonal_up_disc(cx, cz, 0.22, 2.50, basin_bed, Surface::TowerDressedStone);
    pb.octagonal_up_disc(cx, cz, 0.56, 2.52, water, Surface::PoolWater);
    // Double carved PBR masonry pedestal stone bowls (`TowerDressedStone` / `ResidentialLimestone`),
    // rippled `Surface::PoolWater` upper basin & translucent `Surface::Water` jet plume.
    pb.surface_tapered(
        base + Vec3::new(cx, 0.22, cz),
        Vec3::new(1.15, 0.95, 1.15),
        0.62,
        curb,
        Surface::TowerDressedStone,
    );
    pb.surface_tapered(
        base + Vec3::new(cx, 1.14, cz),
        Vec3::new(1.10, 0.34, 1.10),
        1.85,
        limestone,
        Surface::ResidentialLimestone,
    );
    pb.octagonal_up_disc(cx, cz, 1.49, 0.84, water, Surface::PoolWater);
    pb.surface_tapered(
        base + Vec3::new(cx, 1.44, cz),
        Vec3::new(0.56, 0.72, 0.56),
        0.58,
        curb,
        Surface::TowerDressedStone,
    );
    pb.surface_tapered(
        base + Vec3::new(cx, 2.12, cz),
        Vec3::new(0.54, 0.24, 0.54),
        1.72,
        limestone,
        Surface::ResidentialLimestone,
    );
    // Cast-bronze finial nozzle & animated translucent water jet / concentric ripple ring.
    pb.surface_tapered(
        base + Vec3::new(cx, 2.34, cz),
        Vec3::new(0.18, 0.24, 0.18),
        0.52,
        bronze,
        Surface::TowerDressedStone,
    );
    pb.surface_tapered(
        base + Vec3::new(cx, 2.56, cz),
        Vec3::new(0.12, 0.72, 0.12),
        0.24,
        spray,
        Surface::Water,
    );
    pb.octagonal_up_disc(cx, cz, 0.574, 0.44, spray, Surface::PoolWater);

    // 4 raised stone seat-planters cradling multi-tier tapered corner shade trees.
    for (idx, &(px, pz)) in [
        (2.75_f32, 2.75),
        (w - 2.75, 2.75),
        (2.75, d - 2.75),
        (w - 2.75, d - 2.75),
    ]
    .iter()
    .enumerate()
    {
        pb.rect(
            px - 1.32,
            px + 1.32,
            0.18,
            0.62,
            pz - 1.32,
            pz + 1.32,
            limestone,
        );
        pb.rect(px - 1.12, px + 1.12, 0.56, 0.64, pz - 1.12, pz + 1.12, soil);
        pb.rect(
            px - 1.38,
            px + 1.38,
            0.62,
            0.68,
            pz - 1.38,
            pz - 1.06,
            cedar,
        );
        pb.rect(
            px - 1.38,
            px + 1.38,
            0.62,
            0.68,
            pz + 1.06,
            pz + 1.38,
            cedar,
        );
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
        } else {
            pb.shade_tree_fallback(px, 0.62, pz, 2.35, 1.72, idx);
        }
    }

    // 2 cedar-and-steel pergola benches flanking the north & east quadrants + 2 open benches south/west.
    for &(bx, bz) in &[(cx - 3.9, 1.45_f32), (cx + 3.9, d - 1.45)] {
        pb.rect(
            bx - 1.25,
            bx + 1.25,
            0.44,
            0.51,
            bz - 0.32,
            bz + 0.32,
            cedar,
        );
        pb.rect(
            bx - 1.05,
            bx - 0.92,
            0.18,
            0.46,
            bz - 0.26,
            bz + 0.26,
            steel,
        );
        pb.rect(
            bx + 0.92,
            bx + 1.05,
            0.18,
            0.46,
            bz - 0.26,
            bz + 0.26,
            steel,
        );
    }
    // North pergola arbor framing the plaza backdrop.
    pb.rect(5.55, 5.71, 0.18, 2.95, 0.85, 1.01, steel);
    pb.rect(10.29, 10.45, 0.18, 2.95, 0.85, 1.01, steel);
    pb.rect(5.55, 5.71, 0.18, 2.95, 2.45, 2.61, steel);
    pb.rect(10.29, 10.45, 0.18, 2.95, 2.45, 2.61, steel);
    pb.rect(5.40, 10.60, 2.92, 3.06, 0.78, 2.68, steel);
    for bi in 0..9 {
        let sx = 5.65 + bi as f32 * 0.58;
        pb.rect(sx, sx + 0.18, 3.04, 3.16, 0.65, 2.82, cedar);
    }

    // 4 classic black cast-iron globe lamps around the fountain apron.
    for &(lx, lz) in &[
        (4.85_f32, 4.85),
        (11.15, 4.85),
        (4.85, 11.15),
        (11.15, 11.15),
    ] {
        pb.surface_tapered(
            base + Vec3::new(lx, 0.18, lz),
            Vec3::new(0.32, 0.55, 0.32),
            0.52,
            steel,
            Surface::TowerDressedStone,
        );
        pb.rect(
            lx - 0.055,
            lx + 0.055,
            0.70,
            3.25,
            lz - 0.055,
            lz + 0.055,
            steel,
        );
        pb.rect(
            lx - 0.20,
            lx + 0.20,
            3.25,
            3.63,
            lz - 0.20,
            lz + 0.20,
            globe,
        );
        pb.rect(
            lx - 0.16,
            lx + 0.16,
            3.63,
            3.70,
            lz - 0.16,
            lz + 0.16,
            steel,
        );
    }

    // Grounded dressed-limestone & cast-bronze Civic Wayfinding Monument Stele + 4-sided octagonal bezel clock.
    let clx = 13.65_f32;
    let clz = cz - 2.35;
    let brass_bright = color([0.84, 0.69, 0.36], 1.0);
    let dial_ivory = color([0.96, 0.94, 0.88], 1.0);
    // Stepped ashlar limestone plinth & wide dressed-stone monument stele (`1.22 m` wide so the `1.06 m` plaque has zero midair overhang!).
    pb.mesh.surface_oriented_box(
        base + Vec3::new(clx, 0.39, clz),
        Vec3::new(1.38, 0.42, 0.82),
        Quat::IDENTITY,
        curb,
        Surface::TowerDressedStone,
    );
    pb.mesh.surface_oriented_box(
        base + Vec3::new(clx, 0.66, clz),
        Vec3::new(1.28, 0.14, 0.72),
        Quat::IDENTITY,
        limestone,
        Surface::TowerDressedStone,
    );
    pb.mesh.surface_oriented_box(
        base + Vec3::new(clx, 1.84, clz),
        Vec3::new(1.22, 2.24, 0.58),
        Quat::IDENTITY,
        limestone,
        Surface::TowerDressedStone,
    );
    // Cast-bronze side pilasters & recessed brass plaque bezel frame (`0.005 m` flush mount).
    for sx in [-0.57_f32, 0.57] {
        pb.mesh.surface_oriented_box(
            base + Vec3::new(clx + sx, 1.84, clz),
            Vec3::new(0.08, 2.24, 0.62),
            Quat::IDENTITY,
            bronze,
            Surface::TowerDressedStone,
        );
    }
    pb.mesh.surface_oriented_box(
        base + Vec3::new(clx, 1.86, clz + 0.295),
        Vec3::new(1.12, 0.64, 0.024),
        Quat::IDENTITY,
        bronze,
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
    // Cornice capital & cast-bronze pedestal neck supporting the 4-sided octagonal bezel clock.
    pb.mesh.surface_oriented_box(
        base + Vec3::new(clx, 3.04, clz),
        Vec3::new(1.34, 0.16, 0.72),
        Quat::IDENTITY,
        curb,
        Surface::TowerDressedStone,
    );
    pb.surface_tapered(
        base + Vec3::new(clx, 3.12, clz),
        Vec3::new(0.46, 0.36, 0.46),
        0.78,
        bronze,
        Surface::TowerDressedStone,
    );
    // Chamfered 4-sided bronze clock drum (`y = 3.48..4.34`).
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
    // Compute non-orthogonal ("non-L") clock hand angles from `minute_of_day` (nudging exact 90-deg right angles to symmetric V-angles).
    let raw_min_ang = (f32::from(minute_of_day % 60) / 60.0) * TAU;
    let raw_hr_ang = (f32::from(minute_of_day % 720) / 720.0) * TAU;
    let sep = (raw_min_ang - raw_hr_ang).rem_euclid(TAU);
    let (hr_ang, min_ang) =
        if (sep - FRAC_PI_2).abs() < 0.28 || (sep - 3.0 * FRAC_PI_2).abs() < 0.28 {
            (-0.90_f32, 1.05_f32) // Classic 10:10 symmetrical V-angle
        } else {
            (raw_hr_ang, raw_min_ang)
        };
    for face_i in 0..4 {
        let frot = Quat::from_rotation_y(face_i as f32 * FRAC_PI_2);
        let fp = |lx: f32, ly: f32, lz: f32| {
            base + Vec3::new(clx, clock_cy, clz) + frot * Vec3::new(lx, ly, lz)
        };
        // Ivory dial disc (two rotated octagons) + 8-segment cast-brass circular bezel ring.
        for dr in [0.0_f32, FRAC_PI_4] {
            pb.mesh.surface_oriented_box(
                fp(0.0, 0.0, 0.436),
                Vec3::new(0.56, 0.56, 0.016),
                frot * Quat::from_rotation_z(dr),
                dial_ivory,
                Surface::ResidentialLimestone,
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
        // 12 radial brass hour ticks around the dial perimeter.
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
        // Hour hand, minute hand, and central brass arbor boss.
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
    // Stepped bronze pagoda cap + warm glowing civic lantern finial on top (`y = 4.34..4.98`).
    pb.surface_tapered(
        base + Vec3::new(clx, 4.34, clz),
        Vec3::new(0.92, 0.24, 0.92),
        0.42,
        bronze,
        Surface::TowerDressedStone,
    );
    pb.rect(
        clx - 0.15,
        clx + 0.15,
        4.58,
        4.84,
        clz - 0.15,
        clz + 0.15,
        globe,
    );
    pb.surface_tapered(
        base + Vec3::new(clx, 4.84, clz),
        Vec3::new(0.36, 0.18, 0.36),
        0.10,
        brass_bright,
        Surface::TowerDressedStone,
    );

    // Winter windward snow drifts tucked against north pergola & perimeter parapets when snowpack is active.
    if snow.active {
        let snow_tint = color([0.95, 0.97, 1.0], 1.0);
        let drift_h = snow.windward_eave_drift_height_m.clamp(0.18, 0.42);
        // Snow cap along north pergola cedar beams & windward drift behind north parapet.
        pb.mesh.surface_box(
            base + Vec3::new(
                8.0,
                3.20 + snow.roof_snow_cap_thickness_m.clamp(0.06, 0.16) * 0.5,
                1.74,
            ),
            Vec3::new(5.1, snow.roof_snow_cap_thickness_m.clamp(0.06, 0.16), 2.10),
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
