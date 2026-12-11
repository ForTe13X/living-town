//! Thin architectural renderer for authoritative `worldgen::regional::NonGridBuilding` footprints.
//!
//! All parcel containment, road clearance, global 2D SAT packing, door/approach computation, and
//! legacy building suppression live solely in `worldgen::regional::non_grid_town` / `RegionalWorld`
//! so Ring-1 chunk visuals, Ring-2 horizon massing (`distant_lod.rs`), and simulation collision &
//! navigation (`sandbox_world`) always read the exact same geometry.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use sandbox_world::Sandbox;
use worldgen::{
    ChunkCoord, Point,
    design::{ArchitecturalGenre, RoofGrammar},
    regional::{NonGridBuilding, NonGridParcel, ParcelUse, RegionalWorld},
};

use super::{
    Batch, ChunkGeometry, Lod, Surface, Tint, color, surfaces::SurfaceProjection, terrain_surface_y,
};

struct GenreStyle {
    wall_rgb: [f32; 3],
    wall_surface: Surface,
    roof_rgb: [f32; 3],
    roof_surface: Surface,
    trim_rgb: [f32; 3],
    accent_rgb: [f32; 3],
}

fn apply_patina(rgb: [f32; 3], patina: u8) -> [f32; 3] {
    let t = (f32::from(patina) / 100.0 * 0.16).clamp(0.0, 0.16);
    let tone = [0.46, 0.44, 0.41];
    [
        rgb[0] * (1.0 - t) + tone[0] * t,
        rgb[1] * (1.0 - t) + tone[1] * t,
        rgb[2] * (1.0 - t) + tone[2] * t,
    ]
}

fn genre_style(b: &NonGridBuilding) -> GenreStyle {
    let idx = (b.identity.palette_idx % 3) as usize;
    let (wc, ws, rc, rs, tc, ac) = match b.identity.genre {
        ArchitecturalGenre::ArtsAndCrafts => (
            [[0.79, 0.72, 0.58], [0.60, 0.67, 0.61], [0.76, 0.63, 0.50]][idx],
            Surface::Siding,
            [0.34, 0.28, 0.24],
            Surface::Slate,
            [0.44, 0.34, 0.25],
            [0.24, 0.40, 0.34],
        ),
        ArchitecturalGenre::ArtDeco => (
            [[0.85, 0.80, 0.69], [0.79, 0.75, 0.67], [0.82, 0.72, 0.62]][idx],
            Surface::TowerDressedStone,
            [0.64, 0.60, 0.52],
            Surface::Concrete,
            [0.78, 0.66, 0.38],
            [0.19, 0.35, 0.37],
        ),
        ArchitecturalGenre::BauhausModern => (
            [[0.90, 0.89, 0.85], [0.85, 0.86, 0.84], [0.89, 0.86, 0.79]][idx],
            Surface::AuditoriumPlaster,
            [0.74, 0.74, 0.72],
            Surface::Felt,
            [0.22, 0.24, 0.27],
            [0.68, 0.27, 0.22],
        ),
        ArchitecturalGenre::PrairieChicago => (
            [[0.69, 0.44, 0.32], [0.74, 0.53, 0.36], [0.63, 0.41, 0.33]][idx],
            Surface::StripBrick,
            [0.33, 0.27, 0.24],
            Surface::RoofTile,
            [0.82, 0.78, 0.69],
            [0.42, 0.30, 0.21],
        ),
        ArchitecturalGenre::IndustrialHeritage => (
            [[0.60, 0.34, 0.27], [0.55, 0.37, 0.31], [0.66, 0.46, 0.35]][idx],
            Surface::MillBrick,
            [0.31, 0.33, 0.36],
            Surface::Sheet,
            if b.identity.adaptive_reuse {
                [0.74, 0.54, 0.33]
            } else {
                [0.29, 0.30, 0.33]
            },
            if b.identity.adaptive_reuse {
                [0.78, 0.57, 0.34]
            } else {
                [0.24, 0.30, 0.36]
            },
        ),
        ArchitecturalGenre::BeauxArtsHaussmann => (
            [[0.87, 0.83, 0.74], [0.84, 0.79, 0.70], [0.89, 0.85, 0.78]][idx],
            Surface::ResidentialLimestone,
            [0.33, 0.39, 0.46],
            Surface::Slate,
            [0.77, 0.73, 0.64],
            [0.20, 0.23, 0.27],
        ),
        ArchitecturalGenre::NordicTimberBrick => (
            [[0.82, 0.74, 0.58], [0.66, 0.72, 0.69], [0.76, 0.55, 0.42]][idx],
            if idx == 0 {
                Surface::StripBrick
            } else {
                Surface::Siding
            },
            [0.25, 0.28, 0.31],
            Surface::Sheet,
            [0.76, 0.59, 0.39],
            [0.26, 0.36, 0.33],
        ),
        ArchitecturalGenre::MachiyaTimber => (
            [[0.86, 0.83, 0.76], [0.81, 0.77, 0.69], [0.75, 0.71, 0.64]][idx],
            Surface::UpperLimewash,
            [0.24, 0.25, 0.28],
            Surface::RoofTile,
            [0.31, 0.24, 0.19],
            [[0.19, 0.28, 0.44], [0.64, 0.29, 0.21], [0.24, 0.36, 0.29]][idx],
        ),
        ArchitecturalGenre::JapaneseMinimalConcrete => (
            [[0.71, 0.72, 0.71], [0.66, 0.67, 0.66], [0.75, 0.74, 0.72]][idx],
            Surface::Concrete,
            [0.54, 0.55, 0.55],
            Surface::Felt,
            [0.72, 0.54, 0.35],
            [0.20, 0.21, 0.23],
        ),
        ArchitecturalGenre::MassTimberContemporary => (
            [[0.46, 0.54, 0.58], [0.52, 0.58, 0.60], [0.43, 0.50, 0.56]][idx],
            Surface::Concrete,
            [0.31, 0.47, 0.29],
            Surface::Grass,
            [0.78, 0.58, 0.36],
            [0.74, 0.54, 0.33],
        ),
    };
    let p = b.identity.patina;
    GenreStyle {
        wall_rgb: apply_patina(wc, p),
        wall_surface: ws,
        roof_rgb: apply_patina(rc, p / 2),
        roof_surface: rs,
        trim_rgb: apply_patina(tc, p / 2),
        accent_rgb: ac,
    }
}

fn datum_storey_height(b: &NonGridBuilding) -> f32 {
    let base = f32::from(b.identity.block_datum_cm) * 0.01;
    match b.use_kind {
        ParcelUse::Residential => (base - 0.12).clamp(2.65, 2.95),
        ParcelUse::Commercial => (base + 0.16).clamp(2.92, 3.22),
        ParcelUse::Civic => (base + 0.42).clamp(3.18, 3.48),
        ParcelUse::PocketPark => 0.0,
    }
}

pub(super) fn parcel_owner_chunk(parcel: &NonGridParcel) -> ChunkCoord {
    Point::new(
        parcel.obb.center[0].floor() as i32,
        parcel.obb.center[1].floor() as i32,
    )
    .chunk()
}

pub(super) fn kept_legacy_ids(world: &Sandbox, region: &RegionalWorld) -> Vec<Point> {
    let mut ids = Vec::with_capacity(4);
    for id in region
        .non_grid_default_kept_ids()
        .into_iter()
        .flatten()
        .chain(world.pinned_legacy_building())
    {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

pub(super) fn point_in_kept_building(
    region: &RegionalWorld,
    wx: f64,
    wz: f64,
    pad_m: f64,
    kept_ids: &[Point],
) -> bool {
    if kept_ids.is_empty() {
        return false;
    }
    let r = pad_m.ceil() as i32;
    let cx = wx.round() as i32;
    let cz = wz.round() as i32;
    for dz in -r..=r {
        for dx in -r..=r {
            let pt = Point::new(cx + dx, cz + dz);
            if let Some(id) = region.building_id_at(pt)
                && kept_ids.contains(&id)
            {
                return true;
            }
        }
    }
    false
}

/// Shared height and wall/roof tints so Ring-2 distant LOD matches Ring-1 genre identity seamlessly.
pub(super) fn building_massing_spec(b: &NonGridBuilding) -> (f32, Tint, Tint) {
    if b.use_kind == ParcelUse::PocketPark {
        return (
            0.0,
            color([0.4, 0.5, 0.3], 1.0),
            color([0.4, 0.5, 0.3], 1.0),
        );
    }
    let st = genre_style(b);
    let storeys = f32::from(b.storeys.max(1));
    let storey_h = datum_storey_height(b);
    let min_half = b.obb.half_extents[0].min(b.obb.half_extents[1]) as f32;
    let crown = match b.identity.genre.roof_grammar() {
        RoofGrammar::Gable | RoofGrammar::StandingSeamGable => (min_half * 0.46).clamp(1.1, 2.2),
        RoofGrammar::LowHip | RoofGrammar::MachiyaEave => (min_half * 0.34).clamp(0.9, 1.7),
        RoofGrammar::Mansard => 1.85,
        RoofGrammar::SteppedDeco => 1.45,
        RoofGrammar::Sawtooth => 1.35,
        RoofGrammar::FlatCantilever | RoofGrammar::MinimalMonolith => 0.45,
        RoofGrammar::GreenTerrace => 0.78,
    };
    (
        0.24 + storeys * storey_h + crown,
        color(st.wall_rgb, 1.0),
        color(st.roof_rgb, 1.0),
    )
}

fn projected_quad(
    batch: &mut Batch,
    corners: [Vec3; 4],
    u_dir: Vec3,
    v_dir: Vec3,
    tint: Tint,
    surface: Surface,
) {
    batch.projected_surface_face(
        corners,
        tint,
        surface,
        SurfaceProjection {
            origin: corners[0],
            u: u_dir,
            v: v_dir,
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_wall_box_projected(
    batch: &mut Batch,
    center: Vec3,
    rot: Quat,
    hw: f32,
    hd: f32,
    y0: f32,
    y1: f32,
    tint: Tint,
    surface: Surface,
) {
    let pt = |x: f32, y: f32, z: f32| center + rot * Vec3::new(x, y, z);
    let rx = rot * Vec3::X;
    let rz = rot * Vec3::Z;
    let sides = [
        (
            [
                pt(-hw, y0, hd),
                pt(hw, y0, hd),
                pt(hw, y1, hd),
                pt(-hw, y1, hd),
            ],
            rx,
        ),
        (
            [
                pt(hw, y0, -hd),
                pt(-hw, y0, -hd),
                pt(-hw, y1, -hd),
                pt(hw, y1, -hd),
            ],
            -rx,
        ),
        (
            [
                pt(hw, y0, hd),
                pt(hw, y0, -hd),
                pt(hw, y1, -hd),
                pt(hw, y1, hd),
            ],
            -rz,
        ),
        (
            [
                pt(-hw, y0, -hd),
                pt(-hw, y0, hd),
                pt(-hw, y1, hd),
                pt(-hw, y1, -hd),
            ],
            rz,
        ),
    ];
    for (quad, u) in sides {
        projected_quad(batch, quad, u, Vec3::Y, tint, surface);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_facade_openings(
    batch: &mut Batch,
    center: Vec3,
    rot: Quat,
    hw: f32,
    hd: f32,
    base_y: f32,
    storeys: u32,
    storey_h: f32,
    front_side: usize,
    use_kind: ParcelUse,
    accent: Tint,
) {
    let glass = color([0.13, 0.20, 0.27], 1.0);
    let mullion = color([0.84, 0.83, 0.78], 1.0);
    let sill = color([0.74, 0.72, 0.67], 1.0);
    let door_tint = color([0.32, 0.21, 0.14], 1.0);
    let stoop = color([0.68, 0.67, 0.63], 1.0);
    let faces = [
        (0usize, FRAC_PI_2, hw, hd * 2.0),
        (1, -FRAC_PI_2, hw, hd * 2.0),
        (2, 0.0, hd, hw * 2.0),
        (3, std::f32::consts::PI, hd, hw * 2.0),
    ];
    for (side, yaw, depth_off, span) in faces {
        let frot = rot * Quat::from_rotation_y(yaw);
        let is_front = side == front_side;
        let place = |batch: &mut Batch, lx: f32, ly: f32, lz: f32, size: Vec3, tint: Tint| {
            batch.oriented_box(
                center + frot * Vec3::new(lx, base_y + ly, depth_off + lz),
                size,
                frot,
                tint,
            );
        };
        let pitch = if use_kind == ParcelUse::Commercial {
            2.35
        } else {
            2.65
        };
        let cols = ((span - 1.4) / pitch).floor().max(1.0) as i32;
        let step = if cols > 1 {
            (span - 2.0) / (cols - 1) as f32
        } else {
            0.0
        };
        for st in 0..storeys {
            let fy = st as f32 * storey_h;
            if st == 0 && is_front && use_kind == ParcelUse::Commercial {
                let bay_w = (span - 1.5).max(1.8);
                place(batch, 0.0, 1.38, 0.04, Vec3::new(bay_w, 2.25, 0.08), glass);
                place(
                    batch,
                    0.0,
                    2.68,
                    0.10,
                    Vec3::new(bay_w + 0.35, 0.34, 0.20),
                    accent,
                );
                place(
                    batch,
                    0.0,
                    2.40,
                    0.62,
                    Vec3::new(bay_w + 0.15, 0.14, 1.15),
                    accent,
                );
                place(
                    batch,
                    0.0,
                    1.10,
                    0.07,
                    Vec3::new(1.05, 2.15, 0.09),
                    door_tint,
                );
                for c in 0..=cols {
                    let lx = -bay_w * 0.5 + bay_w * (c as f32 / cols as f32);
                    place(batch, lx, 1.38, 0.08, Vec3::new(0.14, 2.30, 0.12), mullion);
                }
                continue;
            }
            for c in 0..cols {
                let lx = if cols == 1 {
                    0.0
                } else {
                    -(span - 2.0) * 0.5 + c as f32 * step
                };
                if st == 0 && is_front && c == cols / 2 {
                    let (dw, dh) = if use_kind == ParcelUse::Civic {
                        (1.65, 2.55)
                    } else {
                        (1.02, 2.15)
                    };
                    place(
                        batch,
                        lx,
                        dh * 0.5,
                        0.05,
                        Vec3::new(dw + 0.22, dh + 0.12, 0.09),
                        mullion,
                    );
                    place(
                        batch,
                        lx,
                        dh * 0.5,
                        0.08,
                        Vec3::new(dw, dh, 0.08),
                        door_tint,
                    );
                    place(
                        batch,
                        lx,
                        0.12,
                        0.56,
                        Vec3::new(dw + 0.9, 0.24, 1.05),
                        stoop,
                    );
                    if use_kind == ParcelUse::Civic {
                        place(
                            batch,
                            lx,
                            dh + 0.38,
                            0.85,
                            Vec3::new(dw + 2.0, 0.28, 1.65),
                            sill,
                        );
                        for sx in [-1.0_f32, 1.0] {
                            place(
                                batch,
                                lx + sx * (dw * 0.5 + 0.72),
                                (dh + 0.24) * 0.5,
                                1.45,
                                Vec3::new(0.28, dh + 0.24, 0.28),
                                sill,
                            );
                        }
                    } else {
                        place(
                            batch,
                            lx,
                            dh + 0.20,
                            0.48,
                            Vec3::new(dw + 0.72, 0.13, 0.88),
                            accent,
                        );
                    }
                    continue;
                }
                let (ww, wh) = match use_kind {
                    ParcelUse::Civic => (1.18, 1.72),
                    ParcelUse::Commercial => (1.12, 1.48),
                    _ => (0.98, 1.24),
                };
                let wy = fy + storey_h * 0.54;
                place(
                    batch,
                    lx,
                    wy,
                    0.04,
                    Vec3::new(ww + 0.14, wh + 0.14, 0.07),
                    mullion,
                );
                place(batch, lx, wy, 0.065, Vec3::new(ww, wh, 0.06), glass);
                place(batch, lx, wy, 0.082, Vec3::new(ww, 0.06, 0.03), mullion);
                place(
                    batch,
                    lx,
                    wy - wh * 0.5 - 0.08,
                    0.10,
                    Vec3::new(ww + 0.26, 0.11, 0.17),
                    sill,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_gable_roof(
    batch: &mut Batch,
    center: Vec3,
    rot: Quat,
    hw: f32,
    hd: f32,
    eave_y: f32,
    ridge_h: f32,
    wall_tint: Tint,
    wall_surface: Surface,
    roof_tint: Tint,
    roof_surface: Surface,
    h: u64,
) {
    let (rrot, rw, rd) = if hw >= hd {
        (rot, hw, hd)
    } else {
        (rot * Quat::from_rotation_y(FRAC_PI_2), hd, hw)
    };
    let pt = |x: f32, y: f32, z: f32| center + rrot * Vec3::new(x, y, z);
    let rx = rrot * Vec3::X;
    let rz = rrot * Vec3::Z;
    let ov_x = 0.34_f32;
    let ov_z = 0.38_f32;
    let ey = eave_y - ridge_h * (ov_z / rd.max(0.5));
    let ry = eave_y + ridge_h;
    let slope_len = rd.hypot(ridge_h).max(0.1);
    let v_pos = (rrot * Vec3::new(0.0, ridge_h, -rd)) / slope_len;
    let v_neg = (rrot * Vec3::new(0.0, ridge_h, rd)) / slope_len;
    projected_quad(
        batch,
        [
            pt(-rw - ov_x, ey, rd + ov_z),
            pt(rw + ov_x, ey, rd + ov_z),
            pt(rw + ov_x, ry, 0.0),
            pt(-rw - ov_x, ry, 0.0),
        ],
        rx,
        v_pos,
        roof_tint,
        roof_surface,
    );
    projected_quad(
        batch,
        [
            pt(rw + ov_x, ey, -rd - ov_z),
            pt(-rw - ov_x, ey, -rd - ov_z),
            pt(-rw - ov_x, ry, 0.0),
            pt(rw + ov_x, ry, 0.0),
        ],
        -rx,
        v_neg,
        roof_tint,
        roof_surface,
    );
    projected_quad(
        batch,
        [
            pt(rw, eave_y, rd),
            pt(rw, eave_y, -rd),
            pt(rw, ry, 0.0),
            pt(rw, ry, 0.0),
        ],
        -rz,
        Vec3::Y,
        wall_tint,
        wall_surface,
    );
    projected_quad(
        batch,
        [
            pt(-rw, eave_y, -rd),
            pt(-rw, eave_y, rd),
            pt(-rw, ry, 0.0),
            pt(-rw, ry, 0.0),
        ],
        rz,
        Vec3::Y,
        wall_tint,
        wall_surface,
    );
    let side_sign = if (h >> 12) & 1 == 0 { 1.0_f32 } else { -1.0 };
    let cx = side_sign * (rw * 0.45);
    let cz = -rd * 0.36;
    let stack_h = ridge_h + 0.95;
    batch.oriented_box(
        pt(cx, eave_y + stack_h * 0.5, cz),
        Vec3::new(0.62, stack_h, 0.62),
        rrot,
        color([0.54, 0.31, 0.25], 1.0),
    );
    batch.oriented_box(
        pt(cx, eave_y + stack_h + 0.07, cz),
        Vec3::new(0.76, 0.14, 0.76),
        rrot,
        color([0.70, 0.69, 0.64], 1.0),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_flat_parapet_roof(
    batch: &mut Batch,
    center: Vec3,
    rot: Quat,
    hw: f32,
    hd: f32,
    roof_y: f32,
    parapet_h: f32,
    trim_tint: Tint,
    h: u64,
) {
    let pt = |x: f32, y: f32, z: f32| center + rot * Vec3::new(x, y, z);
    projected_quad(
        batch,
        [
            pt(-hw, roof_y, hd),
            pt(hw, roof_y, hd),
            pt(hw, roof_y, -hd),
            pt(-hw, roof_y, -hd),
        ],
        rot * Vec3::X,
        rot * Vec3::Z,
        color([0.36, 0.38, 0.40], 1.0),
        Surface::Felt,
    );
    let t = 0.28_f32;
    let py = roof_y + parapet_h * 0.5;
    batch.oriented_box(
        pt(0.0, py, hd - t * 0.5),
        Vec3::new(hw * 2.0 + 0.16, parapet_h, t),
        rot,
        trim_tint,
    );
    batch.oriented_box(
        pt(0.0, py, -hd + t * 0.5),
        Vec3::new(hw * 2.0 + 0.16, parapet_h, t),
        rot,
        trim_tint,
    );
    batch.oriented_box(
        pt(hw - t * 0.5, py, 0.0),
        Vec3::new(t, parapet_h, hd * 2.0),
        rot,
        trim_tint,
    );
    batch.oriented_box(
        pt(-hw + t * 0.5, py, 0.0),
        Vec3::new(t, parapet_h, hd * 2.0),
        rot,
        trim_tint,
    );
    if hw >= 3.4 && hd >= 3.0 {
        let sx = if (h >> 15) & 1 == 0 { 0.34 } else { -0.34 };
        batch.oriented_box(
            pt(hw * sx, roof_y + 0.52, -hd * 0.25),
            Vec3::new(1.55, 1.04, 1.25),
            rot,
            color([0.62, 0.65, 0.67], 1.0),
        );
    }
}

pub(super) fn emit_non_grid_buildings(
    geom: &mut ChunkGeometry,
    region: &RegionalWorld,
    coord: ChunkCoord,
    _lod: Lod,
    pinned_legacy: Option<Point>,
) {
    let origin = coord.origin();
    let ox = f64::from(origin.x);
    let oz = f64::from(origin.y);
    let relief_skirt = if geom.relief.is_some() { 0.9_f32 } else { 0.0 };

    for b in region.non_grid_buildings_in_chunk(coord) {
        if pinned_legacy.is_some_and(|id| region.non_grid_building_overlaps_legacy(&b, id)) {
            continue;
        }
        let cx = (b.obb.center[0] - ox) as f32;
        let cz = (b.obb.center[1] - oz) as f32;
        let base_y = geom
            .relief
            .as_deref()
            .map_or(0.0, |r| terrain_surface_y(r, cx, cz))
            + 0.032;
        let center = Vec3::new(cx, 0.0, cz);
        let rot = Quat::from_rotation_y(-(b.obb.angle_rad as f32));
        let hw = b.obb.half_extents[0] as f32;
        let hd = b.obb.half_extents[1] as f32;
        let h = b.style_hash;
        let storeys = u32::from(b.storeys.max(1));
        let front_side = usize::from(b.front_side);
        let batch = &mut geom.foundation;

        let plinth_h = 0.28 + relief_skirt;
        batch.oriented_box(
            center + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
            Vec3::new(hw * 2.0 + 0.14, plinth_h, hd * 2.0 + 0.14),
            rot,
            color([0.46, 0.46, 0.44], 1.0),
        );
        let wall_y0 = base_y + 0.24;

        if b.use_kind == ParcelUse::PocketPark {
            continue;
        }
        let st = genre_style(&b);
        let wall_tint = color(st.wall_rgb, 1.0);
        let roof_tint = color(st.roof_rgb, 1.0);
        let trim_tint = color(st.trim_rgb, 1.0);
        let accent_tint = color(st.accent_rgb, 1.0);
        let storey_h = datum_storey_height(&b);
        let eave_y = wall_y0 + storeys as f32 * storey_h;

        draw_wall_box_projected(
            batch,
            center,
            rot,
            hw,
            hd,
            wall_y0,
            eave_y,
            wall_tint,
            st.wall_surface,
        );
        emit_genre_roof_and_motifs(
            batch,
            center,
            rot,
            hw,
            hd,
            wall_y0,
            eave_y,
            storeys,
            storey_h,
            front_side,
            b.identity.genre,
            b.identity.adaptive_reuse,
            &st,
            wall_tint,
            roof_tint,
            trim_tint,
            accent_tint,
            h,
        );
        draw_facade_openings(
            batch,
            center,
            rot,
            hw,
            hd,
            wall_y0,
            storeys,
            storey_h,
            front_side,
            b.use_kind,
            accent_tint,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_genre_roof_and_motifs(
    batch: &mut Batch,
    center: Vec3,
    rot: Quat,
    hw: f32,
    hd: f32,
    wall_y0: f32,
    eave_y: f32,
    storeys: u32,
    storey_h: f32,
    front_side: usize,
    genre: ArchitecturalGenre,
    adaptive_reuse: bool,
    st: &GenreStyle,
    wall_tint: Tint,
    roof_tint: Tint,
    trim_tint: Tint,
    accent_tint: Tint,
    h: u64,
) {
    let min_half = hw.min(hd);
    match genre.roof_grammar() {
        RoofGrammar::Gable | RoofGrammar::StandingSeamGable => {
            let pitch_k = if genre == ArchitecturalGenre::NordicTimberBrick {
                0.66
            } else {
                0.56
            };
            let ridge_h = (min_half * pitch_k).clamp(1.4, 2.85);
            draw_gable_roof(
                batch,
                center,
                rot,
                hw,
                hd,
                eave_y,
                ridge_h,
                wall_tint,
                st.wall_surface,
                roof_tint,
                st.roof_surface,
                h,
            );
            // Exposed knee brackets (Arts & Crafts) or crisp warm eave trim fascia (Nordic).
            batch.oriented_box(
                center + Vec3::Y * (eave_y - 0.08),
                Vec3::new(hw * 2.0 + 0.34, 0.16, hd * 2.0 + 0.34),
                rot,
                trim_tint,
            );
            if genre == ArchitecturalGenre::ArtsAndCrafts {
                for sx in [-hw * 0.72, 0.0, hw * 0.72] {
                    for sz in [-hd - 0.12, hd + 0.12] {
                        batch.oriented_box(
                            center + rot * Vec3::new(sx, eave_y - 0.32, sz),
                            Vec3::new(0.16, 0.42, 0.24),
                            rot,
                            trim_tint,
                        );
                    }
                }
            }
        }
        RoofGrammar::LowHip => {
            // Prairie Chicago wide overhanging flat-soffit hip roof + horizontal limestone bands.
            let hip_h = (min_half * 0.38).clamp(1.05, 1.85);
            let eave_w = hw * 2.0 + 1.35;
            let eave_d = hd * 2.0 + 1.35;
            batch.oriented_box(
                center + Vec3::Y * (eave_y + 0.08),
                Vec3::new(eave_w, 0.22, eave_d),
                rot,
                trim_tint,
            );
            let b_corners = [
                center + rot * Vec3::new(-eave_w * 0.5, eave_y + 0.19, -eave_d * 0.5),
                center + rot * Vec3::new(eave_w * 0.5, eave_y + 0.19, -eave_d * 0.5),
                center + rot * Vec3::new(eave_w * 0.5, eave_y + 0.19, eave_d * 0.5),
                center + rot * Vec3::new(-eave_w * 0.5, eave_y + 0.19, eave_d * 0.5),
            ];
            let rw = (hw - min_half * 0.58).max(0.45);
            let rd = (hd - min_half * 0.58).max(0.45);
            let t_corners = [
                center + rot * Vec3::new(-rw, eave_y + hip_h, -rd),
                center + rot * Vec3::new(rw, eave_y + hip_h, -rd),
                center + rot * Vec3::new(rw, eave_y + hip_h, rd),
                center + rot * Vec3::new(-rw, eave_y + hip_h, rd),
            ];
            batch.prism(b_corners, t_corners, roof_tint);
            for s in 1..storeys {
                batch.oriented_box(
                    center + Vec3::Y * (wall_y0 + s as f32 * storey_h),
                    Vec3::new(hw * 2.0 + 0.32, 0.22, hd * 2.0 + 0.32),
                    rot,
                    trim_tint,
                );
            }
        }
        RoofGrammar::SteppedDeco => {
            // Art Deco stepped limestone setback crown, fluted corner piers & brass accent ribs.
            draw_flat_parapet_roof(batch, center, rot, hw, hd, eave_y, 0.62, roof_tint, h);
            batch.oriented_box(
                center + Vec3::Y * (eave_y + 0.72),
                Vec3::new(hw * 2.0 + 0.26, 0.22, hd * 2.0 + 0.26),
                rot,
                trim_tint,
            );
            batch.oriented_box(
                center + Vec3::Y * (eave_y + 0.98),
                Vec3::new(hw * 1.48, 0.68, hd * 1.48),
                rot,
                wall_tint,
            );
            batch.oriented_box(
                center + Vec3::Y * (eave_y + 1.40),
                Vec3::new(hw * 1.02, 0.44, hd * 1.02),
                rot,
                roof_tint,
            );
            let h_mid = (wall_y0 + eave_y) * 0.5;
            let h_span = eave_y - wall_y0 + 0.48;
            for sx in [-hw, 0.0, hw] {
                for sz in [-hd, hd] {
                    batch.oriented_box(
                        center + rot * Vec3::new(sx, h_mid + 0.24, sz),
                        Vec3::new(0.36, h_span, 0.28),
                        rot,
                        roof_tint,
                    );
                }
            }
        }
        RoofGrammar::FlatCantilever => {
            // Bauhaus floating overhanging thin slab + sleek dark horizontal cornice/belt ribbons.
            draw_flat_parapet_roof(batch, center, rot, hw, hd, eave_y, 0.28, trim_tint, h);
            batch.oriented_box(
                center + Vec3::Y * (eave_y + 0.14),
                Vec3::new(hw * 2.0 + 1.05, 0.24, hd * 2.0 + 1.05),
                rot,
                wall_tint,
            );
            for s in 1..storeys {
                batch.oriented_box(
                    center + Vec3::Y * (wall_y0 + s as f32 * storey_h - 0.05),
                    Vec3::new(hw * 2.0 + 0.36, 0.18, hd * 2.0 + 0.36),
                    rot,
                    trim_tint,
                );
            }
        }
        RoofGrammar::Sawtooth => {
            // Industrial Heritage multi-bay north-light sawtooth monitor roof + brick pilasters.
            draw_flat_parapet_roof(batch, center, rot, hw, hd, eave_y, 0.42, roof_tint, h);
            let bays = 3usize;
            let span_x = (hw * 1.84) / bays as f32;
            let glaze = if adaptive_reuse {
                color([0.84, 0.78, 0.58], 1.0)
            } else {
                color([0.56, 0.68, 0.76], 1.0)
            };
            for bi in 0..bays {
                let x0 = -hw * 0.92 + bi as f32 * span_x;
                let x1 = x0 + span_x;
                let xm = 0.5 * (x0 + x1);
                let slope_rot = rot * Quat::from_rotation_z(0.42);
                batch.oriented_box(
                    center + rot * Vec3::new(xm, eave_y + 0.62, 0.0),
                    Vec3::new(span_x * 1.04, 0.18, hd * 1.80),
                    slope_rot,
                    roof_tint,
                );
                batch.oriented_box(
                    center + rot * Vec3::new(x1 - 0.06, eave_y + 0.62, 0.0),
                    Vec3::new(0.14, 1.12, hd * 1.76),
                    rot,
                    glaze,
                );
            }
            let h_mid = (wall_y0 + eave_y) * 0.5;
            for sx in [-hw, hw] {
                for sz in [-hd, 0.0, hd] {
                    batch.oriented_box(
                        center + rot * Vec3::new(sx, h_mid, sz),
                        Vec3::new(0.38, eave_y - wall_y0 + 0.32, 0.38),
                        rot,
                        trim_tint,
                    );
                }
            }
        }
        RoofGrammar::Mansard => {
            // Beaux-Arts Haussmann stone cornice, sloped slate-zinc mansard frustum & dormers.
            let mh = 1.92_f32;
            batch.oriented_box(
                center + Vec3::Y * (eave_y + 0.06),
                Vec3::new(hw * 2.0 + 0.56, 0.28, hd * 2.0 + 0.56),
                rot,
                trim_tint,
            );
            let b_corners = [
                center + rot * Vec3::new(-hw - 0.08, eave_y + 0.20, -hd - 0.08),
                center + rot * Vec3::new(hw + 0.08, eave_y + 0.20, -hd - 0.08),
                center + rot * Vec3::new(hw + 0.08, eave_y + 0.20, hd + 0.08),
                center + rot * Vec3::new(-hw - 0.08, eave_y + 0.20, hd + 0.08),
            ];
            let inset = (min_half * 0.28).clamp(0.75, 1.45);
            let t_corners = [
                center + rot * Vec3::new(-hw + inset, eave_y + mh, -hd + inset),
                center + rot * Vec3::new(hw - inset, eave_y + mh, -hd + inset),
                center + rot * Vec3::new(hw - inset, eave_y + mh, hd - inset),
                center + rot * Vec3::new(-hw + inset, eave_y + mh, hd - inset),
            ];
            batch.prism(b_corners, t_corners, roof_tint);
            // Projecting limestone dormer cheeks on long sides + iron ground belt course.
            for sx in [-hw * 0.48, hw * 0.48] {
                for sz in [-hd + 0.26, hd - 0.26] {
                    batch.oriented_box(
                        center + rot * Vec3::new(sx, eave_y + 0.96, sz),
                        Vec3::new(0.95, 1.05, 0.72),
                        rot,
                        wall_tint,
                    );
                    batch.oriented_box(
                        center + rot * Vec3::new(sx, eave_y + 1.54, sz),
                        Vec3::new(1.08, 0.14, 0.84),
                        rot,
                        accent_tint,
                    );
                }
            }
            batch.oriented_box(
                center + Vec3::Y * (wall_y0 + storey_h),
                Vec3::new(hw * 2.0 + 0.28, 0.20, hd * 2.0 + 0.28),
                rot,
                trim_tint,
            );
        }
        RoofGrammar::MachiyaEave => {
            // East Asian Machiya: charred yakisugi base, projecting tiled hisashi eave, koshi slats & noren.
            let ridge_h = (min_half * 0.36).clamp(1.0, 1.75);
            draw_gable_roof(
                batch,
                center,
                rot,
                hw + 0.42,
                hd + 0.42,
                eave_y,
                ridge_h,
                wall_tint,
                st.wall_surface,
                roof_tint,
                st.roof_surface,
                h,
            );
            // Deep tiled pent canopy (hisashi) & charred timber ground base band.
            let pent_y = wall_y0 + storey_h;
            batch.oriented_box(
                center + Vec3::Y * pent_y,
                Vec3::new(hw * 2.0 + 1.15, 0.20, hd * 2.0 + 1.15),
                rot,
                roof_tint,
            );
            let slat_tint = color([0.46, 0.34, 0.23], 1.0);
            let (f_rot, f_half, f_depth) = match front_side {
                0 => (Quat::from_rotation_y(FRAC_PI_2), hd, hw),
                1 => (Quat::from_rotation_y(-FRAC_PI_2), hd, hw),
                2 => (Quat::IDENTITY, hw, hd),
                _ => (Quat::from_rotation_y(std::f32::consts::PI), hw, hd),
            };
            let srot = rot * f_rot;
            let mut u = -f_half + 0.45;
            while u < f_half - 0.40 {
                if u.abs() > 0.85 {
                    batch.oriented_box(
                        center + srot * Vec3::new(u, wall_y0 + 1.25, f_depth + 0.08),
                        Vec3::new(0.08, 2.25, 0.09),
                        srot,
                        slat_tint,
                    );
                }
                u += 0.28;
            }
            // Split dyed fabric noren curtain banner framed beneath the pent canopy.
            for nx in [-0.46_f32, 0.0, 0.46] {
                batch.oriented_box(
                    center + srot * Vec3::new(nx, wall_y0 + 2.08, f_depth + 0.22),
                    Vec3::new(0.40, 0.62, 0.04),
                    srot,
                    accent_tint,
                );
            }
        }
        RoofGrammar::MinimalMonolith => {
            // Japanese Minimal Concrete: crisp knife-edge flush roof reveal + warm recessed cedar portal.
            draw_flat_parapet_roof(batch, center, rot, hw, hd, eave_y, 0.24, roof_tint, h);
            let (f_rot, f_depth) = match front_side {
                0 => (Quat::from_rotation_y(FRAC_PI_2), hw),
                1 => (Quat::from_rotation_y(-FRAC_PI_2), hw),
                2 => (Quat::IDENTITY, hd),
                _ => (Quat::from_rotation_y(std::f32::consts::PI), hd),
            };
            let srot = rot * f_rot;
            batch.oriented_box(
                center + srot * Vec3::new(0.0, wall_y0 + 1.42, f_depth + 0.09),
                Vec3::new(2.25, 2.75, 0.20),
                srot,
                trim_tint,
            );
            batch.oriented_box(
                center + srot * Vec3::new(hw * 0.48, (wall_y0 + eave_y) * 0.5, f_depth + 0.14),
                Vec3::new(0.20, eave_y - wall_y0 - 0.3, 0.34),
                srot,
                accent_tint,
            );
        }
        RoofGrammar::GreenTerrace => {
            // Mass-Timber Contemporary: thick warm CLT slab bands, timber louvers & lush green roof terrace.
            draw_flat_parapet_roof(batch, center, rot, hw, hd, eave_y, 0.52, trim_tint, h);
            batch.oriented_box(
                center + Vec3::Y * (eave_y + 0.36),
                Vec3::new(hw * 1.72, 0.42, hd * 1.72),
                rot,
                color([0.27, 0.46, 0.26], 1.0),
            );
            for (px, pz) in [
                (-hw * 0.55, -hd * 0.45),
                (hw * 0.52, hd * 0.42),
                (0.0, -hd * 0.32),
            ] {
                batch.oriented_box(
                    center + rot * Vec3::new(px, eave_y + 0.78, pz),
                    Vec3::new(1.35, 0.58, 1.15),
                    rot,
                    color([0.21, 0.40, 0.22], 1.0),
                );
            }
            for s in 1..=storeys {
                batch.oriented_box(
                    center + Vec3::Y * (wall_y0 + s as f32 * storey_h),
                    Vec3::new(hw * 2.0 + 0.52, 0.30, hd * 2.0 + 0.52),
                    rot,
                    trim_tint,
                );
            }
        }
    }
}
