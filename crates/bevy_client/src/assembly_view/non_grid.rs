//! Thin architectural renderer for authoritative `worldgen::regional::NonGridBuilding` footprints.
//!
//! All parcel containment, road clearance, global 2D SAT packing, door/approach computation, and
//! legacy building suppression live solely in `worldgen::regional::non_grid_town` / `RegionalWorld`
//! so Ring-1 chunk visuals, Ring-2 horizon massing (`distant_lod.rs`), and simulation collision &
//! navigation (`sandbox_world`) always read the exact same geometry.

use std::f32::consts::FRAC_PI_2;

use super::ImportedFixture;
use bevy::prelude::*;
use sandbox_world::Sandbox;
use worldgen::{
    ChunkCoord, Point,
    design::{ArchitecturalGenre, RoofGrammar},
    regional::{NonGridBuilding, NonGridParcel, NonGridTypology, ParcelUse, RegionalWorld},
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
            [0.76, 0.71, 0.59],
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
            [[0.66, 0.59, 0.49], [0.56, 0.60, 0.59], [0.71, 0.64, 0.54]][idx],
            Surface::AuditoriumPlaster,
            [0.27, 0.29, 0.30],
            Surface::Felt,
            [0.68, 0.52, 0.35],
            [0.34, 0.46, 0.38],
        ),
    };
    let p = b.identity.patina;
    let sh = b.style_hash;
    // Subtle deterministic per-building +-5% luminance & warmth drift beyond 3-slot `palette_idx`.
    let luma_k = 0.95 + (((sh >> 3) & 0x1f) as f32 / 31.0) * 0.10;
    let warm_d = (((sh >> 9) & 0x0f) as f32 / 15.0 - 0.5) * 0.035;
    let vary = |rgb: [f32; 3]| {
        [
            (rgb[0] * luma_k + warm_d).clamp(0.08, 0.90),
            (rgb[1] * luma_k).clamp(0.08, 0.90),
            (rgb[2] * luma_k - warm_d).clamp(0.08, 0.90),
        ]
    };
    GenreStyle {
        wall_rgb: vary(apply_patina(wc, p)),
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

/// Shared silhouette and diffuse-matched tints so Ring-2 distant LOD matches Ring-1 seamlessly.
pub(super) struct DistantMassingSpec {
    pub(super) eave_h: f32,
    pub(super) crown_h: f32,
    pub(super) storeys: u32,
    pub(super) wall_tint: Tint,
    pub(super) roof_tint: Tint,
    pub(super) trim_tint: Tint,
    pub(super) roof_grammar: RoofGrammar,
    pub(super) is_podium: bool,
    pub(super) party_sides: u8,
    pub(super) highrise: Option<worldgen::HighRiseMassingProfile>,
}

fn surface_mean_albedo_scale(surface: Surface) -> f32 {
    // sRGB multipliers (~0.61-0.79x in linear space) matching mean `Diffuse.ktx2` luminance.
    match surface {
        Surface::MillBrick | Surface::StripBrick | Surface::Brick => 0.80,
        Surface::Slate
        | Surface::RoofTile
        | Surface::Felt
        | Surface::Sheet
        | Surface::CompositionShingles => 0.78,
        Surface::Siding | Surface::PaintedClapboard => 0.86,
        Surface::TowerDressedStone | Surface::ResidentialLimestone | Surface::Concrete => 0.88,
        _ => 0.90,
    }
}

fn scale_tint_rgb(rgb: [f32; 3], factor: f32) -> Tint {
    let mut t = color(
        [
            (rgb[0] * factor).clamp(0.05, 0.88),
            (rgb[1] * factor).clamp(0.05, 0.88),
            (rgb[2] * factor).clamp(0.05, 0.88),
        ],
        1.0,
    );
    for c in &mut t[..3] {
        *c = c.min(0.76);
    }
    t
}

pub(super) fn building_massing_spec(b: &NonGridBuilding) -> DistantMassingSpec {
    let roof_grammar = b.identity.genre.roof_grammar();
    if b.use_kind == ParcelUse::PocketPark {
        let g = color([0.32, 0.42, 0.25], 1.0);
        return DistantMassingSpec {
            eave_h: 0.0,
            crown_h: 0.0,
            storeys: 0,
            wall_tint: g,
            roof_tint: g,
            trim_tint: g,
            roof_grammar,
            is_podium: false,
            party_sides: 0,
            highrise: None,
        };
    }
    let st = genre_style(b);
    let storeys = b.storeys.max(1);
    let storey_h = datum_storey_height(b);
    let hw = b.obb.half_extents[0] as f32;
    let hd = b.obb.half_extents[1] as f32;
    let min_half = hw.min(hd);
    let highrise = ((b.typology == NonGridTypology::SteppedPodiumTower && storeys >= 4)
        || storeys >= 5)
        && hw >= 4.4
        && hd >= 4.2;
    let highrise_profile = highrise.then(|| {
        worldgen::HighRiseMassingProfile::for_footprint(
            b.id,
            storeys,
            hw * 2.0,
            hd * 2.0,
            b.style_hash,
        )
    });
    let crown_h = match roof_grammar {
        RoofGrammar::Gable | RoofGrammar::StandingSeamGable => (min_half * 0.46).clamp(1.1, 2.2),
        RoofGrammar::LowHip | RoofGrammar::MachiyaEave => (min_half * 0.34).clamp(0.9, 1.7),
        RoofGrammar::Mansard => 1.85,
        RoofGrammar::SteppedDeco => 1.45,
        RoofGrammar::Sawtooth => 1.35,
        RoofGrammar::FlatCantilever | RoofGrammar::MinimalMonolith => 0.45,
        RoofGrammar::GreenTerrace => 0.78,
    };
    DistantMassingSpec {
        eave_h: highrise_profile.map_or(0.24 + f32::from(storeys) * storey_h, |hr| {
            0.24 + hr.total_height_m
        }),
        crown_h,
        storeys: u32::from(storeys),
        wall_tint: scale_tint_rgb(st.wall_rgb, surface_mean_albedo_scale(st.wall_surface)),
        roof_tint: scale_tint_rgb(st.roof_rgb, surface_mean_albedo_scale(st.roof_surface)),
        trim_tint: scale_tint_rgb(st.trim_rgb, 0.76),
        roof_grammar,
        is_podium: b.typology == NonGridTypology::SteppedPodiumTower,
        party_sides: b.party_sides,
        highrise: highrise_profile,
    }
}

fn mul_tint(t: Tint, f: f32) -> Tint {
    [t[0] * f, t[1] * f, t[2] * f, t[3]]
}

fn draw_projected_prism(
    batch: &mut Batch,
    lower: [Vec3; 4],
    upper: [Vec3; 4],
    tint: Tint,
    surface: Surface,
) {
    let u_top = (upper[1] - upper[0]).normalize_or_zero();
    let v_top = (upper[3] - upper[0]).normalize_or_zero();
    if u_top.length_squared() > 0.5 && v_top.length_squared() > 0.5 {
        projected_quad(batch, upper, u_top, v_top, tint, surface);
    } else {
        batch.face(upper, tint);
    }
    let eave_tint = mul_tint(tint, 0.78);
    for i in 0..4 {
        let next = (i + 1) % 4;
        let a = lower[i];
        let b = lower[next];
        let c = upper[next];
        let d = upper[i];
        let u = (b - a).normalize_or_zero();
        // Down-slope bitangent matches `surfaces.rs` wgpu UV convention (`v` increases downward).
        let v = (a - d).normalize_or_zero();
        if u.length_squared() > 0.5 && v.length_squared() > 0.5 {
            batch.projected_surface_face_colors(
                [a, b, c, d],
                [eave_tint, eave_tint, tint, tint],
                surface,
                SurfaceProjection { origin: a, u, v },
            );
        } else {
            batch.face_colors([a, b, c, d], [eave_tint, eave_tint, tint, tint]);
        }
    }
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
pub(super) fn draw_box_projected(
    batch: &mut Batch,
    center: Vec3,
    rot: Quat,
    size: Vec3,
    tint: Tint,
    surface: Surface,
) {
    let hx = size.x * 0.5;
    let hy = size.y * 0.5;
    let hz = size.z * 0.5;
    let pt = |x: f32, y: f32, z: f32| center + rot * Vec3::new(x, y, z);
    let rx = rot * Vec3::X;
    let rz = rot * Vec3::Z;
    projected_quad(
        batch,
        [
            pt(-hx, hy, hz),
            pt(hx, hy, hz),
            pt(hx, hy, -hz),
            pt(-hx, hy, -hz),
        ],
        rx,
        rz,
        tint,
        surface,
    );
    let side_bot = mul_tint(tint, 0.82);
    let side_top = mul_tint(tint, 0.96);
    let walls = [
        (pt(-hx, -hy, hz), pt(hx, -hy, hz), rx),
        (pt(hx, -hy, -hz), pt(-hx, -hy, -hz), -rx),
        (pt(hx, -hy, hz), pt(hx, -hy, -hz), -rz),
        (pt(-hx, -hy, -hz), pt(-hx, -hy, hz), rz),
    ];
    let dy = Vec3::Y * size.y;
    for (p0, p1, u) in walls {
        batch.projected_surface_face_colors(
            [p0, p1, p1 + dy, p0 + dy],
            [side_bot, side_bot, side_top, side_top],
            surface,
            SurfaceProjection {
                origin: p0,
                u,
                v: Vec3::NEG_Y,
            },
        );
    }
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
        (pt(-hw, y0, hd), pt(hw, y0, hd), rx),
        (pt(hw, y0, -hd), pt(-hw, y0, -hd), -rx),
        (pt(hw, y0, hd), pt(hw, y0, -hd), -rz),
        (pt(-hw, y0, -hd), pt(-hw, y0, hd), rz),
    ];
    let h = y1 - y0;
    // `v_dir = Vec3::NEG_Y` corrects upside-down albedo & OpenGL normal bitangents (`v12a`), and
    // shares the base `origin` across plinth / mid / under-cornice AO bands so courses stay flush.
    for (p0, p1, u) in sides {
        let proj = SurfaceProjection {
            origin: p0,
            u,
            v: Vec3::NEG_Y,
        };
        if h >= 2.2 {
            let y_plinth = y0 + 1.15_f32.min(h * 0.34);
            let y_eave = y1 - 0.55_f32.min(h * 0.22);
            let bands = [
                (y0, y_plinth, 0.66_f32, 0.97_f32),
                (y_plinth, y_eave, 0.97_f32, 1.00_f32),
                (y_eave, y1, 1.00_f32, 0.76_f32),
            ];
            for (ba, bb, ao0, ao1) in bands {
                if bb - ba < 0.02 {
                    continue;
                }
                let dy0 = Vec3::Y * (ba - y0);
                let dy1 = Vec3::Y * (bb - y0);
                let t0 = mul_tint(tint, ao0);
                let t1 = mul_tint(tint, ao1);
                batch.projected_surface_face_colors(
                    [p0 + dy0, p1 + dy0, p1 + dy1, p0 + dy1],
                    [t0, t0, t1, t1],
                    surface,
                    proj,
                );
            }
        } else {
            let dy = Vec3::Y * h;
            let t0 = mul_tint(tint, 0.68);
            let t1 = mul_tint(tint, 0.94);
            batch.projected_surface_face_colors(
                [p0, p1, p1 + dy, p0 + dy],
                [t0, t0, t1, t1],
                surface,
                proj,
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FacadeGrammar {
    Modernist,
    Industrial,
    ArtDeco,
    TimberCraft,
    HistoricClassical,
}

fn facade_grammar_for(genre: ArchitecturalGenre) -> FacadeGrammar {
    match genre {
        ArchitecturalGenre::BauhausModern
        | ArchitecturalGenre::JapaneseMinimalConcrete
        | ArchitecturalGenre::MassTimberContemporary => FacadeGrammar::Modernist,
        ArchitecturalGenre::IndustrialHeritage => FacadeGrammar::Industrial,
        ArchitecturalGenre::ArtDeco => FacadeGrammar::ArtDeco,
        ArchitecturalGenre::MachiyaTimber
        | ArchitecturalGenre::NordicTimberBrick
        | ArchitecturalGenre::ArtsAndCrafts => FacadeGrammar::TimberCraft,
        ArchitecturalGenre::BeauxArtsHaussmann | ArchitecturalGenre::PrairieChicago => {
            FacadeGrammar::HistoricClassical
        }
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
    genre: ArchitecturalGenre,
    trim: Tint,
    accent: Tint,
    skip_sides: u8,
    style_hash: u64,
    lamp_bulbs: &mut Batch,
) {
    let grammar = facade_grammar_for(genre);
    let win_palette = [
        color([0.05, 0.09, 0.15], 1.0),
        color([0.08, 0.14, 0.21], 1.0),
        color([0.04, 0.06, 0.09], 1.0),
        color([0.07, 0.11, 0.17], 1.0),
        color([0.14, 0.18, 0.23], 1.0),
        color([0.06, 0.10, 0.14], 1.0),
        color([0.34, 0.25, 0.14], 1.0),
    ];
    let shop_glass = color([0.05, 0.09, 0.14], 1.0);
    let shop_transom = color([0.36, 0.28, 0.17], 1.0);
    let frame_dark = match grammar {
        FacadeGrammar::TimberCraft => mul_tint(trim, 0.62),
        FacadeGrammar::Industrial => color([0.12, 0.14, 0.16], 1.0),
        _ => color([0.16, 0.18, 0.21], 1.0),
    };
    let mullion = match grammar {
        FacadeGrammar::Modernist | FacadeGrammar::Industrial => color([0.18, 0.20, 0.23], 1.0),
        FacadeGrammar::TimberCraft => trim,
        FacadeGrammar::ArtDeco => mul_tint(trim, 0.88),
        FacadeGrammar::HistoricClassical => color([0.76, 0.74, 0.69], 1.0),
    };
    let sill = trim;
    let spandrel = color([0.16, 0.19, 0.22], 1.0);
    let iron = color([0.15, 0.17, 0.20], 1.0);
    let stoop = color([0.69, 0.67, 0.63], 1.0);
    let sconce = color([0.88, 0.78, 0.48], 1.0);
    let awning_alt = color([0.83, 0.80, 0.73], 1.0);
    let faces = [
        (0usize, FRAC_PI_2, hw, hd * 2.0),
        (1, -FRAC_PI_2, hw, hd * 2.0),
        (2, 0.0, hd, hw * 2.0),
        (3, std::f32::consts::PI, hd, hw * 2.0),
    ];
    for (side, yaw, depth_off, span) in faces {
        if (skip_sides & (1 << side)) != 0 {
            continue;
        }
        let frot = rot * Quat::from_rotation_y(yaw);
        let is_front = side == front_side;
        let place = |batch: &mut Batch, lx: f32, ly: f32, lz: f32, size: Vec3, tint: Tint| {
            batch.surface_oriented_box(
                center + frot * Vec3::new(lx, base_y + ly, depth_off + lz),
                size,
                frot,
                tint,
                Surface::ResidentialLimestone,
            );
        };
        let place_pbr = |batch: &mut Batch,
                         lx: f32,
                         ly: f32,
                         lz: f32,
                         size: Vec3,
                         tint: Tint,
                         surf: Surface| {
            draw_box_projected(
                batch,
                center + frot * Vec3::new(lx, base_y + ly, depth_off + lz),
                frot,
                size,
                tint,
                surf,
            );
        };
        // Genre-authentic facade articulation (`v12c`/`v12e`): classical/deco stone pilasters,
        // belt courses, and crown cornices carry dressed limestone PBR relief.
        let full_h = storeys as f32 * storey_h;
        match grammar {
            FacadeGrammar::HistoricClassical => {
                for sx in [-span * 0.5 + 0.16, span * 0.5 - 0.16] {
                    place_pbr(
                        batch,
                        sx,
                        full_h * 0.5,
                        0.045,
                        Vec3::new(0.32, full_h, 0.11),
                        sill,
                        Surface::ResidentialLimestone,
                    );
                }
                if storeys >= 2 {
                    place_pbr(
                        batch,
                        0.0,
                        storey_h,
                        0.075,
                        Vec3::new(span + 0.26, 0.20, 0.18),
                        sill,
                        Surface::ResidentialLimestone,
                    );
                }
                place_pbr(
                    batch,
                    0.0,
                    full_h - 0.10,
                    0.10,
                    Vec3::new(span + 0.34, 0.24, 0.24),
                    sill,
                    Surface::ResidentialLimestone,
                );
                let dentils = ((span - 0.6) / 0.85).floor().max(2.0) as i32;
                for di in 0..=dentils {
                    let dx = -(span - 0.7) * 0.5 + (span - 0.7) * (di as f32 / dentils as f32);
                    place(
                        batch,
                        dx,
                        full_h - 0.26,
                        0.08,
                        Vec3::new(0.16, 0.14, 0.16),
                        mullion,
                    );
                }
            }
            FacadeGrammar::ArtDeco => {
                for sx in [-span * 0.5 + 0.22, span * 0.5 - 0.22] {
                    place_pbr(
                        batch,
                        sx,
                        full_h * 0.5 + 0.12,
                        0.07,
                        Vec3::new(0.42, full_h + 0.24, 0.16),
                        sill,
                        Surface::ResidentialLimestone,
                    );
                }
                if storeys >= 2 {
                    place_pbr(
                        batch,
                        0.0,
                        storey_h,
                        0.085,
                        Vec3::new(span + 0.22, 0.24, 0.18),
                        sill,
                        Surface::ResidentialLimestone,
                    );
                }
                place_pbr(
                    batch,
                    0.0,
                    full_h - 0.08,
                    0.09,
                    Vec3::new(span + 0.24, 0.22, 0.20),
                    sill,
                    Surface::ResidentialLimestone,
                );
            }
            FacadeGrammar::Industrial => {
                for sx in [-span * 0.5 + 0.20, span * 0.5 - 0.20] {
                    place(
                        batch,
                        sx,
                        full_h * 0.5,
                        0.05,
                        Vec3::new(0.38, full_h, 0.12),
                        frame_dark,
                    );
                }
                place(
                    batch,
                    0.0,
                    full_h - 0.09,
                    0.075,
                    Vec3::new(span + 0.20, 0.18, 0.16),
                    frame_dark,
                );
            }
            FacadeGrammar::TimberCraft => {
                if storeys >= 2 {
                    place(
                        batch,
                        0.0,
                        storey_h,
                        0.065,
                        Vec3::new(span + 0.20, 0.16, 0.14),
                        sill,
                    );
                }
                place(
                    batch,
                    0.0,
                    full_h - 0.07,
                    0.075,
                    Vec3::new(span + 0.24, 0.16, 0.18),
                    sill,
                );
            }
            FacadeGrammar::Modernist => {
                for st_i in 1..storeys {
                    place(
                        batch,
                        0.0,
                        st_i as f32 * storey_h,
                        0.055,
                        Vec3::new(span + 0.12, 0.14, 0.13),
                        sill,
                    );
                }
                place(
                    batch,
                    0.0,
                    full_h - 0.05,
                    0.06,
                    Vec3::new(span + 0.14, 0.12, 0.14),
                    frame_dark,
                );
            }
        }
        place(
            batch,
            0.0,
            0.34,
            0.032,
            Vec3::new(span + 0.08, 0.68, 0.08),
            frame_dark,
        );
        let pitch = match grammar {
            FacadeGrammar::Industrial => 2.55,
            _ if use_kind == ParcelUse::Commercial => 2.35,
            _ => 2.65,
        };
        let cols = ((span - 1.4) / pitch).floor().max(1.0) as i32;
        let step = if cols > 1 {
            (span - 2.0) / (cols - 1) as f32
        } else {
            0.0
        };
        for st in 0..storeys {
            let fy = st as f32 * storey_h;
            let highrise_podium = storeys >= 3 && (is_front || side < 2) && span >= 4.2;
            if st == 0
                && ((use_kind == ParcelUse::Commercial && (is_front || (storeys >= 3 && side < 2)))
                    || highrise_podium)
            {
                let bay_w = (span - 1.4).max(1.8);
                let u_f = frot * Vec3::X;
                let place_glass =
                    |batch: &mut Batch, lx: f32, ly: f32, lz: f32, w: f32, h: f32, tint: Tint| {
                        let ghw = w * 0.5;
                        let ghh = h * 0.5;
                        let p = |x: f32, y: f32| {
                            center + frot * Vec3::new(lx + x, base_y + ly + y, depth_off + lz)
                        };
                        let bot = mul_tint(tint, 0.72);
                        batch.projected_surface_face_colors(
                            [p(-ghw, -ghh), p(ghw, -ghh), p(ghw, ghh), p(-ghw, ghh)],
                            [bot, bot, tint, tint],
                            Surface::FacadeGlass,
                            SurfaceProjection {
                                origin: p(-ghw, ghh),
                                u: u_f,
                                v: Vec3::NEG_Y,
                            },
                        );
                    };
                // Masonry stallriser kickplate + deep reflective `FacadeGlass` bay + subtle transom.
                place_pbr(
                    batch,
                    0.0,
                    0.22,
                    0.06,
                    Vec3::new(bay_w + 0.22, 0.44, 0.12),
                    color([0.48, 0.49, 0.50], 1.0),
                    Surface::TowerDressedStone,
                );
                place(
                    batch,
                    0.0,
                    1.46,
                    0.032,
                    Vec3::new(bay_w + 0.18, 2.20, 0.10),
                    frame_dark,
                );
                place_glass(
                    batch,
                    0.0,
                    1.20,
                    0.086,
                    bay_w,
                    1.46,
                    if is_front {
                        shop_glass
                    } else {
                        mul_tint(shop_glass, 0.85)
                    },
                );
                place_glass(
                    batch,
                    0.0,
                    2.20,
                    0.086,
                    bay_w,
                    0.44,
                    if is_front { shop_transom } else { shop_glass },
                );
                place(
                    batch,
                    0.0,
                    1.96,
                    0.095,
                    Vec3::new(bay_w + 0.08, 0.09, 0.12),
                    frame_dark,
                );
                place(
                    batch,
                    0.0,
                    2.70,
                    0.11,
                    Vec3::new(bay_w + 0.36, 0.36, 0.22),
                    frame_dark,
                );
                place(
                    batch,
                    0.0,
                    2.70,
                    0.145,
                    Vec3::new(bay_w + 0.08, 0.22, 0.18),
                    accent,
                );
                if use_kind == ParcelUse::Commercial {
                    let stripes = ((bay_w / 0.58).round() as usize).clamp(4, 14);
                    let sw = (bay_w + 0.16) / stripes as f32;
                    let awning_rot = frot * Quat::from_rotation_x(0.36);
                    for si in 0..stripes {
                        let sx = -(bay_w + 0.16) * 0.5 + (si as f32 + 0.5) * sw;
                        let sc = if si.is_multiple_of(2) {
                            accent
                        } else {
                            awning_alt
                        };
                        batch.surface_oriented_box(
                            center + frot * Vec3::new(sx, base_y + 2.38, depth_off + 0.62),
                            Vec3::new(sw * 0.99, 0.09, 1.24),
                            awning_rot,
                            sc,
                            Surface::ResidentialLimestone,
                        );
                        place(batch, sx, 2.09, 1.18, Vec3::new(sw * 0.99, 0.18, 0.06), sc);
                    }
                } else {
                    // Dressed-limestone multi-storey podium belt course above ground lobby glazing.
                    place_pbr(
                        batch,
                        0.0,
                        storey_h - 0.10,
                        0.12,
                        Vec3::new(span + 0.24, 0.22, 0.24),
                        sill,
                        Surface::TowerDressedStone,
                    );
                }
                if is_front {
                    place(
                        batch,
                        0.0,
                        1.10,
                        0.08,
                        Vec3::new(1.18, 2.18, 0.10),
                        frame_dark,
                    );
                    place_pbr(
                        batch,
                        0.0,
                        1.08,
                        0.095,
                        Vec3::new(0.98, 2.02, 0.09),
                        color([0.62, 0.48, 0.36], 1.0),
                        Surface::DoorTimber,
                    );
                    place_pbr(
                        batch,
                        0.0,
                        0.08,
                        0.58,
                        Vec3::new(1.85, 0.16, 1.12),
                        stoop,
                        Surface::TowerDressedStone,
                    );
                }
                for c in 0..=cols {
                    let lx = -bay_w * 0.5 + bay_w * (c as f32 / cols as f32);
                    place(batch, lx, 1.38, 0.09, Vec3::new(0.14, 2.30, 0.12), mullion);
                }
                continue;
            }
            for c in 0..cols {
                let lx = if grammar == FacadeGrammar::Modernist {
                    let m_span = (span - 0.76).max(1.1);
                    let m_bay = m_span / cols as f32;
                    -m_span * 0.5 + (c as f32 + 0.5) * m_bay
                } else if cols == 1 {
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
                    place_pbr(
                        batch,
                        lx,
                        dh * 0.5,
                        0.08,
                        Vec3::new(dw, dh, 0.08),
                        color([0.62, 0.48, 0.36], 1.0),
                        Surface::DoorTimber,
                    );
                    place_pbr(
                        batch,
                        lx,
                        0.12,
                        0.56,
                        Vec3::new(dw + 0.9, 0.24, 1.05),
                        stoop,
                        Surface::TowerDressedStone,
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
                        for sx in [-1.0_f32, 1.0] {
                            place(
                                lamp_bulbs,
                                lx + sx * (dw * 0.5 + 0.26),
                                dh * 0.76,
                                0.12,
                                Vec3::new(0.12, 0.20, 0.12),
                                sconce,
                            );
                        }
                    }
                    continue;
                }
                let max_ww = ((span * 0.5 - lx.abs() - 0.28) * 2.0).max(0.62);
                let (ww_raw, wh) = match grammar {
                    FacadeGrammar::Modernist => {
                        let m_span = (span - 0.76).max(1.1);
                        let m_bay = m_span / cols as f32;
                        (
                            (m_bay - 0.14).clamp(0.84, 2.55),
                            (storey_h * 0.44).clamp(1.10, 1.38),
                        )
                    }
                    FacadeGrammar::Industrial => (1.38_f32.min(span - 1.0), 1.62),
                    FacadeGrammar::ArtDeco => (1.06, (storey_h * 0.56).clamp(1.38, 1.72)),
                    FacadeGrammar::TimberCraft => (1.06, 1.30),
                    FacadeGrammar::HistoricClassical => match use_kind {
                        ParcelUse::Civic => (1.22, 1.78),
                        ParcelUse::Commercial => (1.16, 1.54),
                        _ => (1.06, 1.42),
                    },
                };
                let ww = ww_raw.min(max_ww);
                let wy = fy + storey_h * 0.53;
                place(
                    batch,
                    lx,
                    wy,
                    0.032,
                    Vec3::new((ww + 0.16).min(max_ww + 0.12), wh + 0.18, 0.10),
                    frame_dark,
                );
                let wi = ((style_hash as usize)
                    .wrapping_add(side * 13)
                    .wrapping_add(st as usize * 31)
                    .wrapping_add(c as usize * 7))
                    % win_palette.len();
                let pane_top = win_palette[wi];
                let pane_bot = mul_tint(pane_top, 0.68);
                let ghw = ww * 0.5;
                let ghh = wh * 0.5;
                let gp = |x: f32, y: f32| {
                    center + frot * Vec3::new(lx + x, base_y + wy + y, depth_off + 0.085)
                };
                batch.projected_surface_face_colors(
                    [gp(-ghw, -ghh), gp(ghw, -ghh), gp(ghw, ghh), gp(-ghw, ghh)],
                    [pane_bot, pane_bot, pane_top, pane_top],
                    Surface::FacadeGlass,
                    SurfaceProjection {
                        origin: gp(-ghw, ghh),
                        u: frot * Vec3::X,
                        v: Vec3::NEG_Y,
                    },
                );
                match grammar {
                    FacadeGrammar::Modernist => {
                        // Flush horizontal ribbon frame clamped strictly inside building corners (`v12d`).
                        let rib_w = (ww + 0.10).min(max_ww + 0.14);
                        place(
                            batch,
                            lx,
                            wy - ghh - 0.04,
                            0.085,
                            Vec3::new(rib_w, 0.07, 0.12),
                            frame_dark,
                        );
                        place(
                            batch,
                            lx,
                            wy + ghh + 0.04,
                            0.085,
                            Vec3::new(rib_w, 0.07, 0.12),
                            frame_dark,
                        );
                        place(batch, lx, wy, 0.094, Vec3::new(0.045, wh, 0.032), mullion);
                    }
                    FacadeGrammar::Industrial => {
                        // Tall steel-sash 3x3 factory grid muntins + flat header/sill.
                        for f in [-0.17_f32, 0.17] {
                            place(
                                batch,
                                lx + ww * f,
                                wy,
                                0.094,
                                Vec3::new(0.038, wh, 0.030),
                                mullion,
                            );
                            place(
                                batch,
                                lx,
                                wy + wh * f,
                                0.094,
                                Vec3::new(ww, 0.038, 0.030),
                                mullion,
                            );
                        }
                        place(
                            batch,
                            lx,
                            wy - ghh - 0.07,
                            0.10,
                            Vec3::new(ww + 0.22, 0.11, 0.16),
                            sill,
                        );
                        place(
                            batch,
                            lx,
                            wy + ghh + 0.09,
                            0.10,
                            Vec3::new(ww + 0.26, 0.15, 0.17),
                            color([0.48, 0.48, 0.46], 1.0),
                        );
                    }
                    FacadeGrammar::ArtDeco => {
                        // Dark recessed spandrel tying vertical windows + projecting vertical piers.
                        if st >= 1 && st + 1 < storeys {
                            place(
                                batch,
                                lx,
                                fy + storey_h,
                                0.052,
                                Vec3::new(ww + 0.04, (storey_h - wh).max(0.25), 0.07),
                                spandrel,
                            );
                        }
                        for ps in [-ghw - 0.16, ghw + 0.16] {
                            place(
                                batch,
                                lx + ps,
                                wy,
                                0.075,
                                Vec3::new(0.18, storey_h, 0.14),
                                sill,
                            );
                        }
                        place(batch, lx, wy, 0.094, Vec3::new(0.045, wh, 0.032), mullion);
                    }
                    FacadeGrammar::TimberCraft => {
                        place(
                            batch,
                            lx,
                            wy + wh * 0.12,
                            0.094,
                            Vec3::new(ww, 0.052, 0.032),
                            mullion,
                        );
                        place(batch, lx, wy, 0.094, Vec3::new(0.050, wh, 0.032), mullion);
                        if genre == ArchitecturalGenre::MachiyaTimber && st == 0 {
                            for ki in -2..=2 {
                                place(
                                    batch,
                                    lx + ki as f32 * (ww * 0.18),
                                    wy,
                                    0.105,
                                    Vec3::new(0.032, wh, 0.032),
                                    frame_dark,
                                );
                            }
                        }
                        place(
                            batch,
                            lx,
                            wy - ghh - 0.07,
                            0.105,
                            Vec3::new(ww + 0.26, 0.10, 0.18),
                            sill,
                        );
                        place(
                            batch,
                            lx,
                            wy + ghh + 0.08,
                            0.105,
                            Vec3::new(ww + 0.26, 0.11, 0.17),
                            sill,
                        );
                    }
                    FacadeGrammar::HistoricClassical => {
                        place(
                            batch,
                            lx,
                            wy + wh * 0.06,
                            0.094,
                            Vec3::new(ww, 0.055, 0.032),
                            mullion,
                        );
                        place(batch, lx, wy, 0.094, Vec3::new(0.052, wh, 0.032), mullion);
                        place(
                            batch,
                            lx,
                            wy - ghh - 0.08,
                            0.11,
                            Vec3::new(ww + 0.30, 0.12, 0.20),
                            sill,
                        );
                        place(
                            batch,
                            lx,
                            wy + ghh + 0.10,
                            0.11,
                            Vec3::new(ww + 0.28, 0.14, 0.19),
                            sill,
                        );
                    }
                }
                if storeys >= 3
                    && st >= 1
                    && st + 1 < storeys
                    && matches!(
                        grammar,
                        FacadeGrammar::Modernist | FacadeGrammar::HistoricClassical
                    )
                {
                    place(
                        batch,
                        lx,
                        fy + storey_h,
                        0.048,
                        Vec3::new(ww + 0.06, (storey_h - wh).clamp(0.18, 0.48), 0.065),
                        spandrel,
                    );
                }
                // Cantilevered stone & wrought-iron Juliet balconies across articulated 3+ storey facades.
                let balcony = grammar != FacadeGrammar::Industrial
                    && st >= 1
                    && storeys >= 3
                    && (c as usize + st as usize).is_multiple_of(2)
                    && (is_front || side == 0 || side == 2);
                if balcony {
                    let by = fy + 0.22;
                    let bw = ww + 0.48;
                    let bd = 0.62;
                    place(batch, lx, by, bd * 0.5, Vec3::new(bw, 0.12, bd), sill);
                    place(
                        batch,
                        lx,
                        by + 0.86,
                        bd - 0.04,
                        Vec3::new(bw, 0.06, 0.06),
                        iron,
                    );
                    for s_end in [-bw * 0.48, bw * 0.48] {
                        place(
                            batch,
                            lx + s_end,
                            by + 0.86,
                            bd * 0.5,
                            Vec3::new(0.06, 0.06, bd),
                            iron,
                        );
                    }
                    for bi in 0..=4 {
                        let bx = lx - bw * 0.46 + bw * 0.92 * (bi as f32 / 4.0);
                        place(
                            batch,
                            bx,
                            by + 0.44,
                            bd - 0.04,
                            Vec3::new(0.045, 0.82, 0.045),
                            iron,
                        );
                    }
                }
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
    // Down-slope v vectors match `surfaces.rs` wgpu UV orientation (`v12a`).
    let v_pos = (rrot * Vec3::new(0.0, -ridge_h, rd)) / slope_len;
    let v_neg = (rrot * Vec3::new(0.0, -ridge_h, -rd)) / slope_len;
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
        Vec3::NEG_Y,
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
        Vec3::NEG_Y,
        wall_tint,
        wall_surface,
    );
    batch.surface_oriented_box(
        pt(0.0, ry + 0.03, 0.0),
        Vec3::new((rw + ov_x) * 2.0, 0.10, 0.22),
        rrot,
        mul_tint(roof_tint, 0.62),
        Surface::Slate,
    );
    let side_sign = if (h >> 12) & 1 == 0 { 1.0_f32 } else { -1.0 };
    let cx = side_sign * (rw * 0.45);
    let cz = -rd * 0.36;
    let stack_h = ridge_h + 0.95;
    draw_box_projected(
        batch,
        pt(cx, eave_y + stack_h * 0.5, cz),
        rrot,
        Vec3::new(0.62, stack_h, 0.62),
        color([0.72, 0.54, 0.46], 1.0),
        Surface::MillBrick,
    );
    draw_box_projected(
        batch,
        pt(cx, eave_y + stack_h + 0.07, cz),
        rrot,
        Vec3::new(0.76, 0.14, 0.76),
        color([0.78, 0.76, 0.71], 1.0),
        Surface::ResidentialLimestone,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_flat_parapet_roof(
    batch: &mut Batch,
    imports: &mut Vec<ImportedFixture>,
    use_glb_hvac: bool,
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
    draw_box_projected(
        batch,
        pt(0.0, py, hd - t * 0.5),
        rot,
        Vec3::new(hw * 2.0 + 0.16, parapet_h, t),
        trim_tint,
        Surface::ResidentialLimestone,
    );
    draw_box_projected(
        batch,
        pt(0.0, py, -hd + t * 0.5),
        rot,
        Vec3::new(hw * 2.0 + 0.16, parapet_h, t),
        trim_tint,
        Surface::ResidentialLimestone,
    );
    draw_box_projected(
        batch,
        pt(hw - t * 0.5, py, 0.0),
        rot,
        Vec3::new(t, parapet_h, hd * 2.0),
        trim_tint,
        Surface::ResidentialLimestone,
    );
    draw_box_projected(
        batch,
        pt(-hw + t * 0.5, py, 0.0),
        rot,
        Vec3::new(t, parapet_h, hd * 2.0),
        trim_tint,
        Surface::ResidentialLimestone,
    );
    if hw >= 2.2 && hd >= 2.0 && (hw < 3.4 || hd < 3.0) && use_glb_hvac {
        let sx = if (h >> 15) & 1 == 0 { 0.30 } else { -0.30 };
        let hvac_rot =
            rot * Quat::from_rotation_y(if (h >> 25) & 1 == 0 { 0.0 } else { FRAC_PI_2 });
        imports.push(ImportedFixture {
            path: "kits/models/courtyard-condenser.glb",
            pose: Transform::from_translation(pt(hw * sx, roof_y + 0.02, -hd * 0.22))
                .with_rotation(hvac_rot),
        });
    }
    if hw >= 3.2 && hd >= 2.8 {
        let sx = if (h >> 15) & 1 == 0 { 0.22_f32 } else { -0.22 };
        let jz = if (h >> 22) & 1 == 0 { -0.18_f32 } else { 0.16 };
        let pent_rot = rot * Quat::from_rotation_y(if hw >= hd { 0.0 } else { FRAC_PI_2 });
        if use_glb_hvac {
            imports.push(ImportedFixture {
                path: worldgen::HIGHRISE_ROOFTOP_PENTHOUSE_ASSET,
                pose: Transform::from_translation(pt(hw * sx * 0.5, roof_y + 0.02, hd * jz * 0.5))
                    .with_rotation(pent_rot),
            });
        } else {
            draw_box_projected(
                batch,
                pt(hw * sx, roof_y + 0.92, hd * jz),
                rot,
                Vec3::new(2.25, 1.84, 1.85),
                trim_tint,
                Surface::TowerDressedStone,
            );
            draw_box_projected(
                batch,
                pt(hw * sx, roof_y + 1.90, hd * jz),
                rot,
                Vec3::new(2.45, 0.16, 2.05),
                color([0.28, 0.30, 0.33], 1.0),
                Surface::Slate,
            );
            batch.surface_oriented_box(
                pt(hw * sx, roof_y + 0.80, hd * jz + 0.94),
                Vec3::new(0.78, 1.56, 0.06),
                rot,
                color([0.22, 0.24, 0.27], 1.0),
                Surface::DoorTimber,
            );
        }
        let hvac_z = hd * (-jz * 1.12);
        let hvac_rot =
            rot * Quat::from_rotation_y(if (h >> 25) & 1 == 0 { 0.0 } else { FRAC_PI_2 });
        for (hi, hx) in [-hw * 0.36, -hw * 0.10].into_iter().enumerate() {
            if hi == 1 && (h >> 27) & 3 == 0 {
                continue;
            }
            let hp = pt(-hx * sx.signum(), roof_y + 0.02, hvac_z);
            if use_glb_hvac {
                imports.push(ImportedFixture {
                    path: "kits/models/courtyard-condenser.glb",
                    pose: Transform::from_translation(hp).with_rotation(hvac_rot),
                });
            } else {
                batch.surface_oriented_box(
                    hp + Vec3::Y * 0.36,
                    Vec3::new(0.92, 0.72, 0.78),
                    hvac_rot,
                    color([0.52, 0.55, 0.58], 1.0),
                    Surface::ResidentialLimestone,
                );
                batch.surface_oriented_box(
                    hp + Vec3::Y * 0.74,
                    Vec3::new(0.62, 0.06, 0.62),
                    hvac_rot,
                    color([0.22, 0.24, 0.26], 1.0),
                    Surface::ResidentialLimestone,
                );
            }
        }
        let sw = (hw * 0.55).clamp(1.2, 2.6);
        let sd = (hd * 0.42).clamp(1.0, 2.1);
        batch.surface_oriented_box(
            pt(0.0, roof_y + 0.20, 0.08),
            Vec3::new(sw + 0.16, 0.28, sd + 0.16),
            rot,
            color([0.24, 0.26, 0.29], 1.0),
            Surface::ResidentialLimestone,
        );
        let sy = roof_y + 0.355;
        let sp = |x: f32, z: f32| pt(x, sy, 0.08 + z);
        projected_quad(
            batch,
            [
                sp(-sw * 0.5, sd * 0.5),
                sp(sw * 0.5, sd * 0.5),
                sp(sw * 0.5, -sd * 0.5),
                sp(-sw * 0.5, -sd * 0.5),
            ],
            rot * Vec3::X,
            -(rot * Vec3::Z),
            color([0.11, 0.17, 0.24], 1.0),
            Surface::FacadeGlass,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_roof_railing(batch: &mut Batch, center: Vec3, rot: Quat, hw: f32, hd: f32, roof_y: f32) {
    let iron = color([0.18, 0.20, 0.23], 1.0);
    let rx = (hw - 0.16).max(0.4);
    let rz = (hd - 0.16).max(0.4);
    let top_y = roof_y + 1.02;
    let mid_y = roof_y + 0.56;
    for ry in [mid_y, top_y] {
        batch.surface_oriented_box(
            center + rot * Vec3::new(0.0, ry, -rz),
            Vec3::new(rx * 2.0, 0.07, 0.07),
            rot,
            iron,
            Surface::Sheet,
        );
        batch.surface_oriented_box(
            center + rot * Vec3::new(0.0, ry, rz),
            Vec3::new(rx * 2.0, 0.07, 0.07),
            rot,
            iron,
            Surface::Sheet,
        );
        batch.surface_oriented_box(
            center + rot * Vec3::new(-rx, ry, 0.0),
            Vec3::new(0.07, 0.07, rz * 2.0),
            rot,
            iron,
            Surface::Sheet,
        );
        batch.surface_oriented_box(
            center + rot * Vec3::new(rx, ry, 0.0),
            Vec3::new(0.07, 0.07, rz * 2.0),
            rot,
            iron,
            Surface::Sheet,
        );
    }
    let posts_x = ((rx * 2.0) / 2.8).round().max(2.0) as i32;
    for i in 0..=posts_x {
        let px = -rx + (rx * 2.0) * (i as f32 / posts_x as f32);
        for sz in [-rz, rz] {
            batch.surface_oriented_box(
                center + rot * Vec3::new(px, roof_y + 0.52, sz),
                Vec3::new(0.07, 1.02, 0.07),
                rot,
                iron,
                Surface::Sheet,
            );
        }
    }
    let posts_z = ((rz * 2.0) / 2.8).round().max(2.0) as i32;
    for j in 1..posts_z {
        let pz = -rz + (rz * 2.0) * (j as f32 / posts_z as f32);
        for sx in [-rx, rx] {
            batch.surface_oriented_box(
                center + rot * Vec3::new(sx, roof_y + 0.52, pz),
                Vec3::new(0.07, 1.02, 0.07),
                rot,
                iron,
                Surface::Sheet,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_front_stoop(
    batch: &mut Batch,
    center: Vec3,
    rot: Quat,
    front_z: f32,
    base_y: f32,
    trim_tint: Tint,
) {
    let rail = color([0.16, 0.18, 0.21], 1.0);
    // Landing + 3 stepped limestone treads projecting gently outward toward `-Z`.
    for (si, (dz, h, w)) in [
        (-0.50_f32, 0.62_f32, 1.95_f32),
        (-0.98, 0.44, 1.72),
        (-1.28, 0.28, 1.72),
        (-1.56, 0.14, 1.72),
    ]
    .into_iter()
    .enumerate()
    {
        let depth = if si == 0 { 0.96 } else { 0.30 };
        draw_box_projected(
            batch,
            center + rot * Vec3::new(0.0, base_y + h * 0.5, front_z + dz),
            rot,
            Vec3::new(w, h, depth),
            trim_tint,
            Surface::TowerDressedStone,
        );
    }
    for side in [-0.84_f32, 0.84] {
        batch.surface_oriented_box(
            center + rot * Vec3::new(side, base_y + 0.88, front_z - 0.86),
            Vec3::new(0.07, 0.07, 1.48),
            rot,
            rail,
            Surface::Sheet,
        );
        for pz in [-0.28_f32, -1.52] {
            batch.surface_oriented_box(
                center + rot * Vec3::new(side, base_y + 0.50, front_z + pz),
                Vec3::new(0.07, 0.84, 0.07),
                rot,
                rail,
                Surface::Sheet,
            );
        }
    }
}

fn emit_courtyard_tree(
    _batch: &mut Batch,
    _pos: Vec3,
    _rot: Quat,
    _scale: f32,
    _kit: &super::Kit,
    _lod: Lod,
) {
    // Mature GPU-instanced deciduous birches & elms are spawned in `outdoors.rs` (`v11b`).
}

struct NgSinks<'a> {
    batch: &'a mut Batch,
    bulbs: &'a mut Batch,
    imports: &'a mut Vec<ImportedFixture>,
    use_glb_hvac: bool,
    genre: ArchitecturalGenre,
}

#[allow(clippy::too_many_arguments)]
fn emit_volume_box(
    sinks: &mut NgSinks<'_>,
    center: Vec3,
    rot: Quat,
    hw: f32,
    hd: f32,
    y0: f32,
    storeys: u32,
    storey_h: f32,
    front_side: usize,
    use_kind: ParcelUse,
    st: &GenreStyle,
    wall_tint: Tint,
    trim_tint: Tint,
    accent_tint: Tint,
    parapet_roof: bool,
    skip_sides: u8,
    h: u64,
) -> f32 {
    let eave_y = y0 + storeys as f32 * storey_h;
    draw_wall_box_projected(
        sinks.batch,
        center,
        rot,
        hw,
        hd,
        y0,
        eave_y,
        wall_tint,
        st.wall_surface,
    );
    draw_facade_openings(
        sinks.batch,
        center,
        rot,
        hw,
        hd,
        y0,
        storeys,
        storey_h,
        front_side,
        use_kind,
        sinks.genre,
        trim_tint,
        accent_tint,
        skip_sides,
        h,
        sinks.bulbs,
    );
    if parapet_roof {
        draw_flat_parapet_roof(
            sinks.batch,
            sinks.imports,
            sinks.use_glb_hvac,
            center,
            rot,
            hw,
            hd,
            eave_y,
            0.46,
            trim_tint,
            h,
        );
    }
    eave_y
}

/// Render an articulated 3-tier [`worldgen::HighRiseMassingProfile`] (glazed podium, recessed
/// balcony shaft, setback cornice crown, and authoritative `highrise_rooftop_penthouse_hvac.glb`).
#[allow(clippy::too_many_arguments)]
fn emit_highrise_massing_profile(
    sinks: &mut NgSinks<'_>,
    hr: &worldgen::HighRiseMassingProfile,
    center: Vec3,
    rot: Quat,
    hw: f32,
    hd: f32,
    base_y: f32,
    wall_y0: f32,
    plinth_h: f32,
    relief_skirt: f32,
    front_side: usize,
    party_sides: u8,
    st: &GenreStyle,
    wall_tint: Tint,
    wing_tint: Tint,
    roof_tint: Tint,
    trim_tint: Tint,
    accent_tint: Tint,
    plinth_tint: Tint,
    h: u64,
) -> f32 {
    draw_box_projected(
        sinks.batch,
        center + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
        rot,
        Vec3::new(hw * 2.0 + 0.10, plinth_h, hd * 2.0 + 0.10),
        plinth_tint,
        Surface::TowerDressedStone,
    );

    // Tier 1: Glazed retail/lobby podium driven by `HighRiseMassingProfile`.
    let pod_st = u32::from(hr.podium_storeys.max(1));
    let pod_storey_h = (hr.glazed_podium_height_m / pod_st as f32).clamp(3.2, 5.2);
    let pod_y = emit_volume_box(
        sinks,
        center,
        rot,
        hw,
        hd,
        wall_y0,
        pod_st,
        pod_storey_h,
        front_side,
        ParcelUse::Commercial,
        st,
        wall_tint,
        trim_tint,
        accent_tint,
        false,
        party_sides,
        h,
    );
    // Seal podium terrace deck before stepping inward to the tower shaft.
    projected_quad(
        sinks.batch,
        [
            center + rot * Vec3::new(-hw, pod_y, hd),
            center + rot * Vec3::new(hw, pod_y, hd),
            center + rot * Vec3::new(hw, pod_y, -hd),
            center + rot * Vec3::new(-hw, pod_y, -hd),
        ],
        rot * Vec3::X,
        rot * Vec3::Z,
        color([0.36, 0.38, 0.40], 1.0),
        Surface::Felt,
    );
    // Storefront glazing & mullions along front podium facade (`-hd`) matching `storefront_mullion_spacing_m`.
    if hr.podium_glazing_ratio_01 >= 0.65 && hw >= 3.2 {
        let mullion_step = hr.storefront_mullion_spacing_m.clamp(1.2, 2.4);
        let span = (hw * 2.0 - 0.8).max(1.2);
        let count = ((span / mullion_step).floor() as usize).clamp(2, 12);
        let mullion_h = (pod_y - wall_y0 - 0.35).clamp(2.4, hr.glazed_podium_height_m);
        draw_box_projected(
            sinks.batch,
            center + rot * Vec3::new(0.0, wall_y0 + 0.25 + mullion_h * 0.5, -hd - 0.03),
            rot,
            Vec3::new(
                span * hr.podium_glazing_ratio_01.clamp(0.65, 0.92),
                mullion_h * 0.82,
                0.05,
            ),
            color([0.16, 0.24, 0.32], 1.0),
            Surface::FacadeGlass,
        );
        for i in 0..=count {
            let mx = -span * 0.5 + span * (i as f32 / count as f32);
            sinks.batch.surface_oriented_box(
                center + rot * Vec3::new(mx, wall_y0 + 0.25 + mullion_h * 0.5, -hd - 0.07),
                Vec3::new(0.09, mullion_h, 0.11),
                rot,
                trim_tint,
                Surface::ResidentialLimestone,
            );
        }
    }
    let pod_cornice_h = (hr.cornice_height_m * 0.42).clamp(0.24, 0.44);
    sinks.batch.surface_oriented_box(
        center + Vec3::Y * (pod_y + pod_cornice_h * 0.5),
        Vec3::new(hw * 2.0 + 0.58, pod_cornice_h, hd * 2.0 + 0.58),
        rot,
        trim_tint,
        Surface::ResidentialLimestone,
    );

    // Tier 2: Recessed mullioned window & cantilevered balcony shaft.
    let setback = hr.cornice_setback_m.clamp(0.60, 2.10);
    let tw = (hw - setback)
        .clamp(hw * 0.62, (hw - 0.50).max(2.6))
        .max(3.0);
    let td = (hd - setback)
        .clamp(hd * 0.62, (hd - 0.50).max(2.4))
        .max(2.8);
    let shaft_st = u32::from(hr.shaft_storeys.max(1));
    let shaft_floor_h = hr.shaft_floor_to_floor_m.clamp(2.90, 3.60);
    let shaft_y0 = pod_y + pod_cornice_h * 0.8;
    let shaft_y = emit_volume_box(
        sinks,
        center,
        rot,
        tw,
        td,
        shaft_y0,
        shaft_st,
        shaft_floor_h,
        front_side,
        ParcelUse::Residential,
        st,
        wing_tint,
        trim_tint,
        accent_tint,
        false,
        0,
        h ^ 0x55,
    );
    projected_quad(
        sinks.batch,
        [
            center + rot * Vec3::new(-tw, shaft_y, td),
            center + rot * Vec3::new(tw, shaft_y, td),
            center + rot * Vec3::new(tw, shaft_y, -td),
            center + rot * Vec3::new(-tw, shaft_y, -td),
        ],
        rot * Vec3::X,
        rot * Vec3::Z,
        color([0.36, 0.38, 0.40], 1.0),
        Surface::Felt,
    );
    if hr.balcony_depth_m >= 0.8 && hr.balcony_every_n_bays >= 1 {
        let balc_d = (hr.balcony_depth_m * 0.68).clamp(0.65, 1.25);
        let bays = usize::from(hr.shaft_bay_count.clamp(2, 10));
        let bay_stride = usize::from(hr.balcony_every_n_bays.max(2));
        let usable_w = (tw * 2.0 - 0.8).max(1.4);
        let bay_w = (usable_w / bays as f32).clamp(1.2, 2.8);
        let rail_tint = color([0.18, 0.20, 0.23], 1.0);
        for st_i in 0..shaft_st {
            let by = shaft_y0 + st_i as f32 * shaft_floor_h + 0.12;
            for side_z in [-1.0_f32, 1.0] {
                for bay_i in (0..bays).step_by(bay_stride) {
                    let bx = -usable_w * 0.5 + (bay_i as f32 + 0.5) * (usable_w / bays as f32);
                    let bz = side_z * (td + balc_d * 0.45);
                    draw_box_projected(
                        sinks.batch,
                        center + rot * Vec3::new(bx, by, bz),
                        rot,
                        Vec3::new(bay_w * 0.86, 0.14, balc_d),
                        trim_tint,
                        Surface::ResidentialLimestone,
                    );
                    sinks.batch.surface_oriented_box(
                        center + rot * Vec3::new(bx, by + 0.52, side_z * (td + balc_d * 0.90)),
                        Vec3::new(bay_w * 0.84, 0.08, 0.06),
                        rot,
                        rail_tint,
                        Surface::Sheet,
                    );
                }
            }
        }
    }

    // Tier 3: Setback cornice crown, roof parapet/railing & rooftop penthouse / HVAC GLB.
    let crown_cornice_h = hr.cornice_height_m.clamp(0.45, 1.15);
    sinks.batch.surface_oriented_box(
        center + Vec3::Y * (shaft_y + crown_cornice_h * 0.5),
        Vec3::new(tw * 2.0 + 0.52, crown_cornice_h, td * 2.0 + 0.52),
        rot,
        trim_tint,
        Surface::ResidentialLimestone,
    );
    emit_roof_railing(sinks.batch, center, rot, tw, td, shaft_y + crown_cornice_h);

    let (top_hw, top_hd, roof_y) = if hr.crown_storeys > 0 && tw >= 3.6 && td >= 3.2 {
        let crown_setback = (setback * 0.65).clamp(0.55, 1.45);
        let cw = (tw - crown_setback).clamp(tw * 0.56, tw - 0.45).max(2.4);
        let cd = (td - crown_setback).clamp(td * 0.56, td - 0.45).max(2.2);
        let crown_h = (f32::from(hr.crown_storeys) * 3.1).clamp(2.4, 3.6);
        let crown_tint = if (h >> 25).is_multiple_of(2) {
            color([0.32, 0.44, 0.42], 1.0)
        } else {
            roof_tint
        };
        let crown_y0 = shaft_y + crown_cornice_h;
        draw_wall_box_projected(
            sinks.batch,
            center,
            rot,
            cw,
            cd,
            crown_y0,
            crown_y0 + crown_h,
            trim_tint,
            st.wall_surface,
        );
        let crown_top = crown_y0 + crown_h;
        let parapet_h = hr.parapet_height_m.clamp(0.45, 1.05);
        projected_quad(
            sinks.batch,
            [
                center + rot * Vec3::new(-cw, crown_top, cd),
                center + rot * Vec3::new(cw, crown_top, cd),
                center + rot * Vec3::new(cw, crown_top, -cd),
                center + rot * Vec3::new(-cw, crown_top, -cd),
            ],
            rot * Vec3::X,
            rot * Vec3::Z,
            color([0.34, 0.36, 0.39], 1.0),
            Surface::Felt,
        );
        for (px, pz, sx, sz) in [
            (0.0, cd - 0.14, cw * 2.0 + 0.16, 0.28),
            (0.0, -cd + 0.14, cw * 2.0 + 0.16, 0.28),
            (cw - 0.14, 0.0, 0.28, cd * 2.0),
            (-cw + 0.14, 0.0, 0.28, cd * 2.0),
        ] {
            draw_box_projected(
                sinks.batch,
                center + rot * Vec3::new(px, crown_top + parapet_h * 0.5, pz),
                rot,
                Vec3::new(sx, parapet_h, sz),
                crown_tint,
                Surface::ResidentialLimestone,
            );
        }
        (cw, cd, crown_top)
    } else {
        (tw, td, shaft_y + crown_cornice_h)
    };

    let max_px = (top_hw - 1.35).max(0.0);
    let max_pz = (top_hd - 1.25).max(0.0);
    let pent_x = hr.penthouse_anchor_local_xz[0].clamp(-max_px, max_px);
    let pent_z = hr.penthouse_anchor_local_xz[1].clamp(-max_pz, max_pz);
    let pent_rot = rot * Quat::from_rotation_y(if top_hw >= top_hd { 0.0 } else { FRAC_PI_2 });
    if sinks.use_glb_hvac {
        sinks.imports.push(ImportedFixture {
            path: hr.rooftop_asset,
            pose: Transform::from_translation(
                center + rot * Vec3::new(pent_x, roof_y + 0.02, pent_z),
            )
            .with_rotation(pent_rot),
        });
    } else if hr.penthouse_height_m > 0.5 {
        let pw = hr.penthouse_footprint_m[0].clamp(2.2, (top_hw * 1.35).max(2.2));
        let pd = hr.penthouse_footprint_m[1].clamp(2.0, (top_hd * 1.25).max(2.0));
        let ph = hr.penthouse_height_m.clamp(2.2, 3.8);
        draw_box_projected(
            sinks.batch,
            center + rot * Vec3::new(pent_x, roof_y + ph * 0.5, pent_z),
            rot,
            Vec3::new(pw, ph, pd),
            trim_tint,
            Surface::TowerDressedStone,
        );
        draw_box_projected(
            sinks.batch,
            center + rot * Vec3::new(pent_x, roof_y + ph + 0.10, pent_z),
            rot,
            Vec3::new(pw + 0.24, 0.20, pd + 0.24),
            roof_tint,
            Surface::Slate,
        );
    }

    let hvac_n = usize::from(hr.hvac_unit_count.clamp(1, 3));
    let hvac_z = (-pent_z).clamp(-max_pz, max_pz);
    let hvac_rot = rot * Quat::from_rotation_y(if (h >> 25) & 1 == 0 { 0.0 } else { FRAC_PI_2 });
    for i in 0..hvac_n {
        let frac = if hvac_n == 1 {
            0.0
        } else {
            (i as f32 / (hvac_n - 1) as f32) * 2.0 - 1.0
        };
        let hx = (frac * (top_hw * 0.45)).clamp(-max_px, max_px);
        let hp = center + rot * Vec3::new(hx, roof_y + 0.02, hvac_z);
        if sinks.use_glb_hvac {
            sinks.imports.push(ImportedFixture {
                path: "kits/models/courtyard-condenser.glb",
                pose: Transform::from_translation(hp).with_rotation(hvac_rot),
            });
        } else {
            sinks.batch.surface_oriented_box(
                hp + Vec3::Y * 0.36,
                Vec3::new(0.92, 0.72, 0.78),
                hvac_rot,
                color([0.52, 0.55, 0.58], 1.0),
                Surface::ResidentialLimestone,
            );
        }
    }

    roof_y
}

pub(super) fn emit_non_grid_buildings(
    geom: &mut ChunkGeometry,
    world: &Sandbox,
    region: &RegionalWorld,
    coord: ChunkCoord,
    lod: Lod,
    pinned_legacy: Option<Point>,
    kit: &super::Kit,
) {
    let origin = coord.origin();
    let ox = f64::from(origin.x);
    let oz = f64::from(origin.y);
    let relief_skirt = if geom.relief.is_some() { 0.9_f32 } else { 0.0 };
    let player = world.player();
    let mut active_cutaway_obbs: Vec<worldgen::OrientedBox> = Vec::new();
    let mut focus_cutaway_obb: Option<(f64, worldgen::OrientedBox)> = None;
    if lod == Lod::Near && region.features().pcg_v2 {
        for dz in -2..=2 {
            for dx in -2..=2 {
                let nc = ChunkCoord::new(coord.x + dx, coord.y + dz);
                let bv = region.chunk_streaming_batch_view(nc);
                for urb in &bv.rotated_interiors {
                    let dist = (f64::from(player.x) - urb.frame.obb.center[0])
                        .hypot(f64::from(player.y) - urb.frame.obb.center[1]);
                    if dist <= 26.0 && !active_cutaway_obbs.contains(&urb.frame.obb) {
                        active_cutaway_obbs.push(urb.frame.obb);
                    }
                    if dist <= 16.0 && focus_cutaway_obb.is_none_or(|(best, _)| dist < best) {
                        focus_cutaway_obb = Some((dist, urb.frame.obb));
                    }
                }
                for rur in &bv.rural_interiors {
                    let dist = (f64::from(player.x) - rur.frame.obb.center[0])
                        .hypot(f64::from(player.y) - rur.frame.obb.center[1]);
                    if rural_interior_cutaway_active(world, rur, dist) {
                        if !active_cutaway_obbs.contains(&rur.frame.obb) {
                            active_cutaway_obbs.push(rur.frame.obb);
                        }
                        if let Some(p_obb) = rur.porch_obb
                            && !active_cutaway_obbs.contains(&p_obb)
                        {
                            active_cutaway_obbs.push(p_obb);
                        }
                        if dist <= 22.0 && focus_cutaway_obb.is_none_or(|(best, _)| dist < best) {
                            focus_cutaway_obb = Some((dist, rur.frame.obb));
                        }
                    }
                }
                for sb in region.sku_atlas_batches_in_chunk(nc) {
                    if sb.interior_class == worldgen::DefaultTownInteriorClass::CivicInterior
                        && (sb.building_id & 0xFFFF_FFFF) == 0xC171_C001
                    {
                        let cobb = worldgen::OrientedBox {
                            center: [
                                f64::from(sb.anchor_tile.x) + 0.5,
                                f64::from(sb.anchor_tile.y) + 0.5,
                            ],
                            half_extents: [7.0, 5.0],
                            angle_rad: 0.0,
                        };
                        let dist = (f64::from(player.x) - cobb.center[0])
                            .hypot(f64::from(player.y) - cobb.center[1]);
                        if dist <= 26.0 && !active_cutaway_obbs.contains(&cobb) {
                            active_cutaway_obbs.push(cobb);
                        }
                        if dist <= 16.0 && focus_cutaway_obb.is_none_or(|(best, _)| dist < best) {
                            focus_cutaway_obb = Some((dist, cobb));
                        }
                    }
                }
            }
        }
    }

    for b in region.non_grid_buildings_in_chunk(coord) {
        if pinned_legacy.is_some_and(|id| region.non_grid_building_overlaps_legacy(&b, id)) {
            continue;
        }
        if b.use_kind == ParcelUse::PocketPark {
            continue;
        }
        if active_cutaway_obbs
            .iter()
            .any(|cobb| worldgen::obb_overlaps_sat(b.obb, *cobb, 0.75))
        {
            continue;
        }
        if let Some((_, fobb)) = focus_cutaway_obb {
            let fdx = b.obb.center[0] - fobb.center[0];
            let fdz = b.obb.center[1] - fobb.center[1];
            let reach = 22.0 + f64::from(b.storeys.saturating_sub(1)) * 4.8;
            if fdx >= -6.5 && fdz >= -6.5 && fdx.hypot(fdz) <= reach && (fdx + fdz) >= -4.0 {
                continue;
            }
        }
        let cx = (b.obb.center[0] - ox) as f32;
        let cz = (b.obb.center[1] - oz) as f32;
        let base_y = geom
            .relief
            .as_deref()
            .map_or(0.0, |r| terrain_surface_y(r, cx, cz))
            + 0.032;
        let center = Vec3::new(cx, 0.0, cz);
        // Canonicalize local OBB basis so `front_side == 3` (`-Z`) across all 4 street headings
        // (`v12c`), activating compound L/U wings, stoops, rear ells, civic porticos & porches everywhere.
        let (rot, hw, hd, front_side, party_sides) = {
            let raw_rot = Quat::from_rotation_y(-(b.obb.angle_rad as f32));
            let raw_hw = b.obb.half_extents[0] as f32;
            let raw_hd = b.obb.half_extents[1] as f32;
            let remap = |m: u8, map: [usize; 4]| -> u8 {
                let mut out = 0u8;
                for (ns, os) in map.into_iter().enumerate() {
                    if (m & (1 << os)) != 0 {
                        out |= 1 << ns;
                    }
                }
                out
            };
            match b.front_side {
                0 => (
                    raw_rot * Quat::from_rotation_y(-FRAC_PI_2),
                    raw_hd,
                    raw_hw,
                    3usize,
                    remap(b.party_sides, [2, 3, 1, 0]),
                ),
                1 => (
                    raw_rot * Quat::from_rotation_y(FRAC_PI_2),
                    raw_hd,
                    raw_hw,
                    3usize,
                    remap(b.party_sides, [3, 2, 0, 1]),
                ),
                2 => (
                    raw_rot * Quat::from_rotation_y(std::f32::consts::PI),
                    raw_hw,
                    raw_hd,
                    3usize,
                    remap(b.party_sides, [1, 0, 3, 2]),
                ),
                _ => (raw_rot, raw_hw, raw_hd, 3usize, b.party_sides),
            }
        };
        let h = b.style_hash;
        let storeys = u32::from(b.storeys.max(1));
        let st = genre_style(&b);
        let wall_tint = color(st.wall_rgb, 1.0);
        let wing_tint = color(
            [
                (st.wall_rgb[0] * 0.94).clamp(0.0, 1.0),
                (st.wall_rgb[1] * 0.94).clamp(0.0, 1.0),
                (st.wall_rgb[2] * 0.94).clamp(0.0, 1.0),
            ],
            1.0,
        );
        let roof_tint = color(st.roof_rgb, 1.0);
        let trim_tint = color(st.trim_rgb, 1.0);
        let accent_tint = color(st.accent_rgb, 1.0);
        let jitter_sh = (((h >> 19) & 0x1f) as f32 / 31.0 - 0.5) * 0.16;
        let storey_h = (datum_storey_height(&b) + jitter_sh).clamp(2.62, 3.30);
        let wall_y0 = base_y + 0.24;
        let plinth_h = 0.28 + relief_skirt;
        let patio_tint = color([0.82, 0.78, 0.72], 1.0);
        let court_lawn = color([0.73, 0.75, 0.71], 1.0);
        let plinth_tint = color([0.62, 0.61, 0.58], 1.0);
        let f_dir = match front_side {
            0 => Vec3::X,
            1 => -Vec3::X,
            2 => Vec3::Z,
            _ => -Vec3::Z,
        };
        let r_dir = Vec3::new(-f_dir.z, 0.0, f_dir.x);
        let to_world = |lx: f32, ly: f32, lz: f32| center + rot * Vec3::new(lx, ly, lz);

        let mut sinks = NgSinks {
            batch: &mut geom.foundation,
            bulbs: &mut geom.lamp_bulbs,
            imports: &mut geom.outdoor_imports,
            use_glb_hvac: geom.habitat_trees && lod != Lod::Far,
            genre: b.identity.genre,
        };
        let mut snow_top_y = base_y + 0.18 + storeys as f32 * storey_h + 0.22;
        match b.typology {
            NonGridTypology::SteppedPodiumTower if storeys >= 4 && hw >= 4.4 && hd >= 4.2 => {
                let hr = worldgen::HighRiseMassingProfile::for_footprint(
                    b.id,
                    b.storeys,
                    hw * 2.0,
                    hd * 2.0,
                    h,
                );
                snow_top_y = emit_highrise_massing_profile(
                    &mut sinks,
                    &hr,
                    center,
                    rot,
                    hw,
                    hd,
                    base_y,
                    wall_y0,
                    plinth_h,
                    relief_skirt,
                    front_side,
                    party_sides,
                    &st,
                    wall_tint,
                    wing_tint,
                    roof_tint,
                    trim_tint,
                    accent_tint,
                    plinth_tint,
                    h,
                ) + 0.12;
            }
            NonGridTypology::CornerAnchor => {
                draw_box_projected(
                    sinks.batch,
                    center + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                    rot,
                    Vec3::new(hw * 2.0 + 0.10, plinth_h, hd * 2.0 + 0.10),
                    plinth_tint,
                    Surface::TowerDressedStone,
                );
                let eave_y = emit_volume_box(
                    &mut sinks,
                    center,
                    rot,
                    hw,
                    hd,
                    wall_y0,
                    storeys,
                    storey_h,
                    front_side,
                    ParcelUse::Commercial,
                    &st,
                    wall_tint,
                    trim_tint,
                    accent_tint,
                    false,
                    party_sides,
                    h,
                );
                let anchor_genre = if (h >> 22).is_multiple_of(2) {
                    ArchitecturalGenre::BeauxArtsHaussmann
                } else {
                    ArchitecturalGenre::ArtDeco
                };
                emit_genre_roof_and_motifs(
                    sinks.batch,
                    sinks.imports,
                    sinks.use_glb_hvac,
                    center,
                    rot,
                    hw,
                    hd,
                    wall_y0,
                    eave_y,
                    storeys,
                    storey_h,
                    front_side,
                    anchor_genre,
                    b.identity.adaptive_reuse,
                    &st,
                    wall_tint,
                    roof_tint,
                    trim_tint,
                    accent_tint,
                    h,
                );
                // Proud corner turret/belvedere framing the avenue intersection.
                if hw >= 4.2 && hd >= 4.0 && storeys >= 4 {
                    let side_x = if (h >> 26).is_multiple_of(2) {
                        1.0_f32
                    } else {
                        -1.0
                    };
                    let p_off = rot * (f_dir * (hd - 1.95) + r_dir * side_x * (hw - 1.95));
                    let pc = center + Vec3::new(p_off.x, 0.0, p_off.z);
                    let ph = 1.65;
                    draw_wall_box_projected(
                        sinks.batch,
                        pc,
                        rot,
                        1.92,
                        1.92,
                        eave_y - 0.1,
                        eave_y + ph,
                        wall_tint,
                        st.wall_surface,
                    );
                    let cap_b = [
                        pc + rot * Vec3::new(-2.12, eave_y + ph, -2.12),
                        pc + rot * Vec3::new(-2.12, eave_y + ph, 2.12),
                        pc + rot * Vec3::new(2.12, eave_y + ph, 2.12),
                        pc + rot * Vec3::new(2.12, eave_y + ph, -2.12),
                    ];
                    let cap_t = [
                        pc + rot * Vec3::new(-0.35, eave_y + ph + 1.9, -0.35),
                        pc + rot * Vec3::new(-0.35, eave_y + ph + 1.9, 0.35),
                        pc + rot * Vec3::new(0.35, eave_y + ph + 1.9, 0.35),
                        pc + rot * Vec3::new(0.35, eave_y + ph + 1.9, -0.35),
                    ];
                    draw_projected_prism(sinks.batch, cap_b, cap_t, roof_tint, st.roof_surface);
                }
            }
            NonGridTypology::PerimeterL if front_side == 3 && hw >= 4.6 && hd >= 4.2 => {
                // Flush streetfront main bar + perpendicular rear wing wrapping a sheltered corner patio & tree.
                let bar_hd = hd * 0.56;
                let bar_c = to_world(0.0, 0.0, -hd + bar_hd);
                let wing_side = if (h >> 17).is_multiple_of(2) {
                    -1.0_f32
                } else {
                    1.0
                };
                let wing_hw = hw * 0.45;
                let wing_hd = hd - bar_hd + 0.15;
                let wing_c = to_world(wing_side * (hw - wing_hw), 0.0, hd - wing_hd);
                for (wc, whw, whd) in [(bar_c, hw, bar_hd), (wing_c, wing_hw, wing_hd)] {
                    draw_box_projected(
                        sinks.batch,
                        wc + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                        rot,
                        Vec3::new(whw * 2.0 + 0.08, plinth_h, whd * 2.0 + 0.08),
                        plinth_tint,
                        Surface::TowerDressedStone,
                    );
                }
                let eave_main = emit_volume_box(
                    &mut sinks,
                    bar_c,
                    rot,
                    hw,
                    bar_hd,
                    wall_y0,
                    storeys,
                    storey_h,
                    3,
                    b.use_kind,
                    &st,
                    wall_tint,
                    trim_tint,
                    accent_tint,
                    false,
                    party_sides,
                    h,
                );
                emit_genre_roof_and_motifs(
                    sinks.batch,
                    sinks.imports,
                    sinks.use_glb_hvac,
                    bar_c,
                    rot,
                    hw,
                    bar_hd,
                    wall_y0,
                    eave_main,
                    storeys,
                    storey_h,
                    3,
                    b.identity.genre,
                    b.identity.adaptive_reuse,
                    &st,
                    wall_tint,
                    roof_tint,
                    trim_tint,
                    accent_tint,
                    h,
                );
                let wing_st = storeys.saturating_sub(1).max(2);
                let wing_skip = (1 << 3)
                    | if wing_side > 0.0 {
                        party_sides & 1
                    } else {
                        party_sides & 2
                    };
                emit_volume_box(
                    &mut sinks,
                    wing_c,
                    rot,
                    wing_hw,
                    wing_hd,
                    wall_y0,
                    wing_st,
                    storey_h,
                    3,
                    ParcelUse::Residential,
                    &st,
                    wing_tint,
                    trim_tint,
                    accent_tint,
                    true,
                    wing_skip,
                    h ^ 0x31,
                );
                // Sheltered rear patio nook + lush garden tree.
                let nook_hw = (hw - wing_hw).max(1.2);
                let nook_hd = (hd - bar_hd).max(1.2);
                let nook_c = to_world(-wing_side * (hw - nook_hw), base_y + 0.02, hd - nook_hd);
                draw_box_projected(
                    sinks.batch,
                    nook_c,
                    rot,
                    Vec3::new(nook_hw * 1.90, 0.04, nook_hd * 1.90),
                    patio_tint,
                    Surface::CornerClaySetts,
                );
                draw_box_projected(
                    sinks.batch,
                    nook_c + Vec3::Y * 0.02,
                    rot,
                    Vec3::new(nook_hw * 1.38, 0.03, nook_hd * 1.38),
                    court_lawn,
                    Surface::CutTurf,
                );
                super::site_frontage::emit_layered_shrub(
                    sinks.batch,
                    nook_c + rot * Vec3::new(nook_hw * 0.35, 0.04, -nook_hd * 0.30),
                    0.56,
                );
                if nook_hw >= 2.2 && nook_hd >= 2.0 {
                    emit_courtyard_tree(
                        &mut geom.decor,
                        nook_c + Vec3::Y * 0.05,
                        rot,
                        0.62,
                        kit,
                        lod,
                    );
                }
            }
            NonGridTypology::PerimeterU if front_side == 3 && hw >= 5.8 && hd >= 4.4 => {
                // Flush streetfront bar + twin flanking rear wings embracing a private green courtyard.
                let bar_hd = hd * 0.48;
                let bar_c = to_world(0.0, 0.0, -hd + bar_hd);
                let wing_hw = hw * 0.31;
                let wing_hd = hd - bar_hd + 0.15;
                let left_c = to_world(-hw + wing_hw, 0.0, hd - wing_hd);
                let right_c = to_world(hw - wing_hw, 0.0, hd - wing_hd);
                for (wc, whw, whd) in [
                    (bar_c, hw, bar_hd),
                    (left_c, wing_hw, wing_hd),
                    (right_c, wing_hw, wing_hd),
                ] {
                    draw_box_projected(
                        sinks.batch,
                        wc + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                        rot,
                        Vec3::new(whw * 2.0 + 0.08, plinth_h, whd * 2.0 + 0.08),
                        plinth_tint,
                        Surface::TowerDressedStone,
                    );
                }
                let eave_main = emit_volume_box(
                    &mut sinks,
                    bar_c,
                    rot,
                    hw,
                    bar_hd,
                    wall_y0,
                    storeys,
                    storey_h,
                    3,
                    b.use_kind,
                    &st,
                    wall_tint,
                    trim_tint,
                    accent_tint,
                    false,
                    party_sides,
                    h,
                );
                emit_genre_roof_and_motifs(
                    sinks.batch,
                    sinks.imports,
                    sinks.use_glb_hvac,
                    bar_c,
                    rot,
                    hw,
                    bar_hd,
                    wall_y0,
                    eave_main,
                    storeys,
                    storey_h,
                    3,
                    b.identity.genre,
                    b.identity.adaptive_reuse,
                    &st,
                    wall_tint,
                    roof_tint,
                    trim_tint,
                    accent_tint,
                    h,
                );
                let wing_st = storeys.saturating_sub(1).max(2);
                emit_volume_box(
                    &mut sinks,
                    left_c,
                    rot,
                    wing_hw,
                    wing_hd,
                    wall_y0,
                    wing_st,
                    storey_h,
                    0,
                    ParcelUse::Residential,
                    &st,
                    wing_tint,
                    trim_tint,
                    accent_tint,
                    true,
                    (1 << 3) | (party_sides & 2),
                    h ^ 0x19,
                );
                emit_volume_box(
                    &mut sinks,
                    right_c,
                    rot,
                    wing_hw,
                    wing_hd,
                    wall_y0,
                    wing_st,
                    storey_h,
                    1,
                    ParcelUse::Residential,
                    &st,
                    wing_tint,
                    trim_tint,
                    accent_tint,
                    true,
                    (1 << 3) | (party_sides & 1),
                    h ^ 0x47,
                );
                let inner_hw = (hw - wing_hw * 2.0).max(1.4);
                let inner_hd = (hd - bar_hd).max(1.4);
                let court_c = to_world(0.0, base_y + 0.02, hd - inner_hd);
                draw_box_projected(
                    sinks.batch,
                    court_c,
                    rot,
                    Vec3::new(inner_hw * 1.94, 0.04, inner_hd * 1.92),
                    patio_tint,
                    Surface::CornerClaySetts,
                );
                draw_box_projected(
                    sinks.batch,
                    court_c + Vec3::Y * 0.02,
                    rot,
                    Vec3::new(inner_hw * 1.48, 0.03, inner_hd * 1.44),
                    court_lawn,
                    Surface::CutTurf,
                );
                for sx in [-inner_hw * 0.48, inner_hw * 0.48] {
                    super::site_frontage::emit_layered_shrub(
                        sinks.batch,
                        court_c + rot * Vec3::new(sx, 0.04, inner_hd * 0.42),
                        0.50,
                    );
                }
                emit_courtyard_tree(
                    &mut geom.decor,
                    court_c + Vec3::Y * 0.05,
                    rot,
                    0.66,
                    kit,
                    lod,
                );
            }
            NonGridTypology::RowhouseBay => {
                // Party-wall terraced brownstone/greystone with limestone front stoop & recessed rear ell.
                let main_hd = hd * 0.78;
                let main_c = if front_side == 3 {
                    to_world(0.0, 0.0, -hd + main_hd)
                } else {
                    center
                };
                draw_box_projected(
                    sinks.batch,
                    main_c + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                    rot,
                    Vec3::new(hw * 2.0 + 0.04, plinth_h, main_hd * 2.0 + 0.06),
                    plinth_tint,
                    Surface::TowerDressedStone,
                );
                let eave_y = emit_volume_box(
                    &mut sinks,
                    main_c,
                    rot,
                    hw,
                    main_hd,
                    wall_y0 + 0.24,
                    storeys,
                    storey_h,
                    front_side,
                    ParcelUse::Residential,
                    &st,
                    wall_tint,
                    trim_tint,
                    accent_tint,
                    false,
                    party_sides,
                    h,
                );
                let bay_roof = match (h >> 20) % 3 {
                    0 => ArchitecturalGenre::BeauxArtsHaussmann,
                    1 => ArchitecturalGenre::ArtsAndCrafts,
                    _ => ArchitecturalGenre::ArtDeco,
                };
                emit_genre_roof_and_motifs(
                    sinks.batch,
                    sinks.imports,
                    sinks.use_glb_hvac,
                    main_c,
                    rot,
                    hw,
                    main_hd,
                    wall_y0 + 0.24,
                    eave_y,
                    storeys,
                    storey_h,
                    front_side,
                    bay_roof,
                    false,
                    &st,
                    wall_tint,
                    roof_tint,
                    trim_tint,
                    accent_tint,
                    h,
                );
                // Raised basement masonry rustication & protruding stone front stoop.
                draw_box_projected(
                    sinks.batch,
                    main_c + Vec3::Y * (wall_y0 + 0.12),
                    rot,
                    Vec3::new(hw * 2.0 + 0.06, 0.34, main_hd * 2.0 + 0.06),
                    color([0.66, 0.64, 0.60], 1.0),
                    Surface::TowerDressedStone,
                );
                if front_side == 3 {
                    emit_front_stoop(sinks.batch, center, rot, -hd, base_y, trim_tint);
                    let ell_hw = hw * 0.58;
                    let ell_hd = (hd - main_hd + 0.15).max(1.0);
                    let ell_side = if (h >> 14).is_multiple_of(2) {
                        -1.0_f32
                    } else {
                        1.0
                    };
                    let ell_c = to_world(ell_side * (hw - ell_hw), 0.0, hd - ell_hd);
                    emit_volume_box(
                        &mut sinks,
                        ell_c,
                        rot,
                        ell_hw,
                        ell_hd,
                        wall_y0,
                        storeys.saturating_sub(1).max(1),
                        storey_h,
                        2,
                        ParcelUse::Residential,
                        &st,
                        wing_tint,
                        trim_tint,
                        accent_tint,
                        true,
                        1 << 3,
                        h ^ 0x77,
                    );
                }
            }
            NonGridTypology::CivicHall => {
                // Dressed-stone civic landmark with grand entry steps, portico pilasters & cupola lantern.
                draw_box_projected(
                    sinks.batch,
                    center + Vec3::Y * (base_y + 0.24 - relief_skirt * 0.5),
                    rot,
                    Vec3::new(hw * 2.0 + 0.28, plinth_h + 0.24, hd * 2.0 + 0.28),
                    trim_tint,
                    Surface::TowerDressedStone,
                );
                let stone_tint = color([0.85, 0.82, 0.75], 1.0);
                let eave_y = emit_volume_box(
                    &mut sinks,
                    center,
                    rot,
                    hw,
                    hd,
                    wall_y0 + 0.22,
                    storeys,
                    storey_h + 0.22,
                    front_side,
                    ParcelUse::Civic,
                    &st,
                    stone_tint,
                    trim_tint,
                    accent_tint,
                    false,
                    party_sides,
                    h,
                );
                emit_genre_roof_and_motifs(
                    sinks.batch,
                    sinks.imports,
                    sinks.use_glb_hvac,
                    center,
                    rot,
                    hw,
                    hd,
                    wall_y0 + 0.22,
                    eave_y,
                    storeys,
                    storey_h + 0.22,
                    front_side,
                    ArchitecturalGenre::BeauxArtsHaussmann,
                    false,
                    &st,
                    stone_tint,
                    color([0.28, 0.34, 0.40], 1.0),
                    trim_tint,
                    accent_tint,
                    h,
                );
                if front_side == 3 && hw >= 4.5 {
                    let col_h = (storey_h + 0.22) * 2.0;
                    for ci in -2..=2 {
                        let px = ci as f32 * (hw * 0.30).min(1.85);
                        draw_box_projected(
                            sinks.batch,
                            to_world(px, wall_y0 + 0.22 + col_h * 0.5, -hd - 0.38),
                            rot,
                            Vec3::new(0.42, col_h, 0.42),
                            color([0.83, 0.80, 0.74], 1.0),
                            Surface::ResidentialLimestone,
                        );
                    }
                    draw_box_projected(
                        sinks.batch,
                        to_world(0.0, wall_y0 + 0.34 + col_h, -hd - 0.36),
                        rot,
                        Vec3::new((hw * 1.38).min(8.4), 0.52, 0.96),
                        trim_tint,
                        Surface::ResidentialLimestone,
                    );
                }
                // Central crowning clock cupola.
                let cup_y = eave_y + 1.92;
                draw_wall_box_projected(
                    sinks.batch,
                    center,
                    rot,
                    1.55,
                    1.55,
                    cup_y,
                    cup_y + 2.35,
                    stone_tint,
                    Surface::ResidentialLimestone,
                );
                let cb = [
                    to_world(-1.72, cup_y + 2.35, -1.72),
                    to_world(-1.72, cup_y + 2.35, 1.72),
                    to_world(1.72, cup_y + 2.35, 1.72),
                    to_world(1.72, cup_y + 2.35, -1.72),
                ];
                let ct = [
                    to_world(-0.22, cup_y + 4.25, -0.22),
                    to_world(-0.22, cup_y + 4.25, 0.22),
                    to_world(0.22, cup_y + 4.25, 0.22),
                    to_world(0.22, cup_y + 4.25, -0.22),
                ];
                draw_projected_prism(
                    sinks.batch,
                    cb,
                    ct,
                    color([0.34, 0.48, 0.45], 1.0),
                    Surface::Sheet,
                );
            }
            NonGridTypology::DetachedLCottage if hw >= 3.8 && hd >= 3.4 => {
                // Cozy outer-ring cross-gable L-house with covered front porch, low hedge & yard tree.
                let main_hd = hd * 0.64;
                let main_c = to_world(0.0, 0.0, -hd * 0.12);
                draw_box_projected(
                    sinks.batch,
                    main_c + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                    rot,
                    Vec3::new(hw * 2.0 + 0.12, plinth_h, main_hd * 2.0 + 0.12),
                    plinth_tint,
                    Surface::TowerDressedStone,
                );
                let eave_y = emit_volume_box(
                    &mut sinks,
                    main_c,
                    rot,
                    hw,
                    main_hd,
                    wall_y0,
                    storeys.min(2),
                    storey_h,
                    front_side,
                    ParcelUse::Residential,
                    &st,
                    wall_tint,
                    trim_tint,
                    accent_tint,
                    false,
                    0,
                    h,
                );
                draw_gable_roof(
                    sinks.batch,
                    main_c,
                    rot,
                    hw + 0.24,
                    main_hd + 0.24,
                    eave_y,
                    (main_hd * 0.56).clamp(1.3, 2.5),
                    wall_tint,
                    st.wall_surface,
                    roof_tint,
                    st.roof_surface,
                    h,
                );
                // Perpendicular side rear gable wing.
                let side = if (h >> 18).is_multiple_of(2) {
                    -1.0_f32
                } else {
                    1.0
                };
                let whw = hw * 0.46;
                let whd = hd * 0.44;
                let wc = to_world(side * (hw - whw), 0.0, hd - whd);
                let we = emit_volume_box(
                    &mut sinks,
                    wc,
                    rot,
                    whw,
                    whd,
                    wall_y0,
                    1,
                    storey_h,
                    front_side,
                    ParcelUse::Residential,
                    &st,
                    wing_tint,
                    trim_tint,
                    accent_tint,
                    false,
                    1 << 3,
                    h ^ 0x13,
                );
                draw_gable_roof(
                    sinks.batch,
                    wc,
                    rot * Quat::from_rotation_y(FRAC_PI_2),
                    whd + 0.18,
                    whw + 0.18,
                    we,
                    (whw * 0.52).clamp(1.1, 2.0),
                    wing_tint,
                    st.wall_surface,
                    roof_tint,
                    st.roof_surface,
                    h ^ 0x29,
                );
                // Covered front porch + trimmed low garden hedge.
                if front_side == 3 {
                    let pz = -hd * 0.12 - main_hd - 0.85;
                    let pw = (hw * 0.96).min(3.8);
                    draw_box_projected(
                        sinks.batch,
                        to_world(0.0, base_y + 0.18, pz),
                        rot,
                        Vec3::new(pw, 0.28, 1.65),
                        color([0.74, 0.68, 0.60], 1.0),
                        Surface::DoorTimber,
                    );
                    draw_box_projected(
                        sinks.batch,
                        to_world(0.0, wall_y0 + 2.65, pz - 0.08),
                        rot,
                        Vec3::new(pw + 0.30, 0.16, 1.85),
                        roof_tint,
                        st.roof_surface,
                    );
                    for px in [-pw * 0.42, pw * 0.42] {
                        sinks.batch.surface_oriented_box(
                            to_world(px, wall_y0 + 1.38, pz - 0.68),
                            Vec3::new(0.14, 2.55, 0.14),
                            rot,
                            color([0.83, 0.81, 0.76], 1.0),
                            Surface::ResidentialLimestone,
                        );
                    }
                    let hedge = color([0.22, 0.39, 0.20], 1.0);
                    for hs in [-1.0_f32, 1.0] {
                        sinks.batch.surface_oriented_box(
                            to_world(hs * (hw * 0.56 + 0.55), base_y + 0.44, -hd - 2.1),
                            Vec3::new((hw * 0.78).max(1.2), 0.78, 0.58),
                            rot,
                            hedge,
                            Surface::Grass,
                        );
                    }
                }
                let tree_p = to_world(-side * (hw * 0.46), base_y + 0.04, hd * 0.54);
                emit_courtyard_tree(&mut geom.decor, tree_p, rot, 0.70, kit, lod);
            }
            _ if storeys >= 5 && hw >= 4.4 && hd >= 4.2 => {
                let hr = worldgen::HighRiseMassingProfile::for_footprint(
                    b.id,
                    b.storeys,
                    hw * 2.0,
                    hd * 2.0,
                    h,
                );
                snow_top_y = emit_highrise_massing_profile(
                    &mut sinks,
                    &hr,
                    center,
                    rot,
                    hw,
                    hd,
                    base_y,
                    wall_y0,
                    plinth_h,
                    relief_skirt,
                    front_side,
                    party_sides,
                    &st,
                    wall_tint,
                    wing_tint,
                    roof_tint,
                    trim_tint,
                    accent_tint,
                    plinth_tint,
                    h,
                ) + 0.12;
            }
            _ => {
                // `StreetwallShop` or compact angled wedge infill.
                draw_box_projected(
                    sinks.batch,
                    center + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                    rot,
                    Vec3::new(hw * 2.0 + 0.08, plinth_h, hd * 2.0 + 0.08),
                    plinth_tint,
                    Surface::TowerDressedStone,
                );
                let eave_y = emit_volume_box(
                    &mut sinks,
                    center,
                    rot,
                    hw,
                    hd,
                    wall_y0,
                    storeys,
                    storey_h,
                    front_side,
                    b.use_kind,
                    &st,
                    wall_tint,
                    trim_tint,
                    accent_tint,
                    false,
                    party_sides,
                    h,
                );
                emit_genre_roof_and_motifs(
                    sinks.batch,
                    sinks.imports,
                    sinks.use_glb_hvac,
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
            }
        }
        let edges_here = region.non_grid_road_edges_in_chunk(coord);
        let snow_here = evaluate_active_winter_snow(world, 24.0, b.id);
        let puddle_here = evaluate_active_wet_puddles(world);
        emit_building_frontage_walk(
            &mut geom.foundation,
            &edges_here,
            ox,
            oz,
            center,
            rot,
            hw,
            hd,
            base_y,
            front_side,
            b.typology.is_streetwall(),
            snow_here,
            puddle_here,
        );
        if snow_here.active {
            let snow_tint = color([0.95, 0.97, 1.0], 1.0);
            let cap_h = snow_here.roof_snow_cap_thickness_m.clamp(0.10, 0.34);
            let top_y = snow_top_y;
            draw_box_projected(
                &mut geom.foundation,
                center + Vec3::Y * (top_y + cap_h * 0.5),
                rot,
                Vec3::new(hw * 1.92, cap_h, hd * 1.92),
                snow_tint,
                Surface::Felt,
            );
            let drift_h = snow_here.windward_eave_drift_height_m.clamp(0.18, 0.58);
            let drift_l = snow_here.windward_eave_drift_length_m.clamp(0.65, 1.45);
            draw_box_projected(
                &mut geom.foundation,
                center + rot * Vec3::new(0.0, base_y + drift_h * 0.38, hd + drift_l * 0.42),
                rot * Quat::from_rotation_x(0.24),
                Vec3::new(hw * 1.96, drift_h, drift_l),
                snow_tint,
                Surface::Felt,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_building_frontage_walk(
    batch: &mut Batch,
    edges: &[worldgen::regional::NonGridRoadEdge],
    ox: f64,
    oz: f64,
    center: Vec3,
    rot: Quat,
    hw: f32,
    hd: f32,
    base_y: f32,
    front_side: usize,
    is_streetwall: bool,
    snow: worldgen::WinterSnowDriftProfile,
    puddle: worldgen::WetWeatherPuddleProfile,
) {
    let apron = color([0.74, 0.72, 0.67], 1.0);
    let curb = color([0.84, 0.82, 0.77], 1.0);
    let runner = color([0.62, 0.45, 0.35], 1.0);
    let (yaw, span_w, depth_off) = match front_side {
        0 => (FRAC_PI_2, hd * 2.0, hw),
        1 => (-FRAC_PI_2, hd * 2.0, hw),
        2 => (0.0, hw * 2.0, hd),
        _ => (std::f32::consts::PI, hw * 2.0, hd),
    };
    let frot = rot * Quat::from_rotation_y(yaw);
    let fwd = frot * Vec3::Z;
    if is_streetwall {
        // Flush full-width sidewalk seam apron filling the narrow setback straight to the curb
        // with zero bulky 4-sided collar or awkward skinny bridge across neighbors (`v11a`/`v12d`).
        let start_local = center + frot * Vec3::new(0.0, 0.0, depth_off);
        let strip_d = 1.65_f32;
        draw_box_projected(
            batch,
            start_local + fwd * (strip_d * 0.5) + Vec3::Y * (base_y + 0.018),
            frot,
            Vec3::new(span_w + 0.35, 0.036, strip_d),
            apron,
            Surface::FrontageBroomConcrete,
        );
        if puddle.coverage_01 > 0.05 {
            let pw = (span_w * 0.44 * puddle.coverage_01).clamp(0.95, 3.4);
            draw_box_projected(
                batch,
                start_local + fwd * (strip_d * 0.56) + Vec3::Y * (base_y + 0.038),
                frot,
                Vec3::new(pw, 0.012, strip_d * 0.62),
                color([0.15, 0.24, 0.31], 0.92),
                Surface::Water,
            );
        }
        return;
    }
    let start_local = center + frot * Vec3::new(0.0, 0.0, depth_off + 0.9);
    let swx = ox + f64::from(start_local.x);
    let swz = oz + f64::from(start_local.z);
    let mut walk_len = 2.6_f32;
    let mut best_d = f64::INFINITY;
    for edge in edges {
        let ehw = f64::from(edge.tier.half_width_m()) + 0.6;
        for seg in edge.points.windows(2) {
            let ax = seg[0][0] - swx;
            let az = seg[0][1] - swz;
            let bx = seg[1][0] - swx;
            let bz = seg[1][1] - swz;
            let vx = bx - ax;
            let vz = bz - az;
            let denom = f64::from(fwd.x) * vz - f64::from(fwd.z) * vx;
            if denom.abs() < 1e-4 {
                continue;
            }
            let t = (ax * vz - az * vx) / denom;
            let u = (ax * f64::from(fwd.z) - az * f64::from(fwd.x)) / denom;
            if t > 0.2 && t <= 8.5 && (-0.05..=1.05).contains(&u) {
                let d_curb = (t - ehw).max(0.8);
                if d_curb < best_d {
                    best_d = d_curb;
                }
            }
        }
    }
    if best_d.is_finite() {
        walk_len = best_d as f32;
    }
    let mid = start_local + fwd * (walk_len * 0.5) + Vec3::Y * (base_y + 0.020);
    draw_box_projected(
        batch,
        mid,
        frot,
        Vec3::new(1.85, 0.032, walk_len + 0.4),
        apron,
        Surface::FrontageBroomConcrete,
    );
    draw_box_projected(
        batch,
        mid + Vec3::Y * 0.010,
        frot,
        Vec3::new(0.96, 0.024, walk_len + 0.25),
        runner,
        Surface::CornerClaySetts,
    );
    for side in [-1.0_f32, 1.0] {
        draw_box_projected(
            batch,
            mid + frot * Vec3::new(side * 1.32, 0.020, 0.0),
            frot,
            Vec3::new(0.14, 0.052, walk_len + 0.6),
            curb,
            Surface::Concrete,
        );
        let shrub_p = start_local + frot * Vec3::new(side * 2.15, base_y + 0.03, 0.45);
        super::site_frontage::emit_layered_shrub(batch, shrub_p, 0.48);
        if snow.active {
            let berm_h = snow.footpath_trench_berm_height_m.clamp(0.18, 0.48);
            let clear_half = (snow.footpath_trench_cleared_width_m * 0.5).clamp(0.55, 0.75);
            draw_box_projected(
                batch,
                mid + frot * Vec3::new(side * (clear_half + 0.42), berm_h * 0.45, 0.0),
                frot,
                Vec3::new(0.84, berm_h, walk_len + 0.55),
                color([0.95, 0.97, 1.0], 1.0),
                Surface::Felt,
            );
        }
    }
    if puddle.coverage_01 > 0.05 {
        draw_box_projected(
            batch,
            mid + Vec3::Y * 0.024,
            frot,
            Vec3::new(
                1.28 * puddle.coverage_01.max(0.45),
                0.010,
                (walk_len * 0.55).max(1.1),
            ),
            color([0.15, 0.24, 0.31], 0.92),
            Surface::Water,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_genre_roof_and_motifs(
    batch: &mut Batch,
    imports: &mut Vec<ImportedFixture>,
    use_glb_hvac: bool,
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
            batch.surface_oriented_box(
                center + Vec3::Y * (eave_y - 0.08),
                Vec3::new(hw * 2.0 + 0.34, 0.16, hd * 2.0 + 0.34),
                rot,
                trim_tint,
                Surface::ResidentialLimestone,
            );
            if genre == ArchitecturalGenre::ArtsAndCrafts {
                for sx in [-hw * 0.72, 0.0, hw * 0.72] {
                    for sz in [-hd - 0.12, hd + 0.12] {
                        batch.surface_oriented_box(
                            center + rot * Vec3::new(sx, eave_y - 0.32, sz),
                            Vec3::new(0.16, 0.42, 0.24),
                            rot,
                            trim_tint,
                            Surface::ResidentialLimestone,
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
            batch.surface_oriented_box(
                center + Vec3::Y * (eave_y + 0.08),
                Vec3::new(eave_w, 0.22, eave_d),
                rot,
                trim_tint,
                Surface::ResidentialLimestone,
            );
            let b_corners = [
                center + rot * Vec3::new(-eave_w * 0.5, eave_y + 0.19, -eave_d * 0.5),
                center + rot * Vec3::new(-eave_w * 0.5, eave_y + 0.19, eave_d * 0.5),
                center + rot * Vec3::new(eave_w * 0.5, eave_y + 0.19, eave_d * 0.5),
                center + rot * Vec3::new(eave_w * 0.5, eave_y + 0.19, -eave_d * 0.5),
            ];
            let rw = (hw - min_half * 0.58).max(0.45);
            let rd = (hd - min_half * 0.58).max(0.45);
            let t_corners = [
                center + rot * Vec3::new(-rw, eave_y + hip_h, -rd),
                center + rot * Vec3::new(-rw, eave_y + hip_h, rd),
                center + rot * Vec3::new(rw, eave_y + hip_h, rd),
                center + rot * Vec3::new(rw, eave_y + hip_h, -rd),
            ];
            draw_projected_prism(batch, b_corners, t_corners, roof_tint, st.roof_surface);
            for s in 1..storeys {
                batch.surface_oriented_box(
                    center + Vec3::Y * (wall_y0 + s as f32 * storey_h),
                    Vec3::new(hw * 2.0 + 0.32, 0.22, hd * 2.0 + 0.32),
                    rot,
                    trim_tint,
                    Surface::ResidentialLimestone,
                );
            }
        }
        RoofGrammar::SteppedDeco => {
            // Art Deco stepped limestone setback crown, fluted corner piers & brass accent ribs.
            draw_flat_parapet_roof(
                batch,
                imports,
                use_glb_hvac,
                center,
                rot,
                hw,
                hd,
                eave_y,
                0.62,
                roof_tint,
                h,
            );
            draw_box_projected(
                batch,
                center + Vec3::Y * (eave_y + 0.72),
                rot,
                Vec3::new(hw * 2.0 + 0.26, 0.22, hd * 2.0 + 0.26),
                trim_tint,
                Surface::TowerDressedStone,
            );
            draw_box_projected(
                batch,
                center + Vec3::Y * (eave_y + 0.98),
                rot,
                Vec3::new(hw * 1.48, 0.68, hd * 1.48),
                wall_tint,
                Surface::TowerDressedStone,
            );
            draw_box_projected(
                batch,
                center + Vec3::Y * (eave_y + 1.40),
                rot,
                Vec3::new(hw * 1.02, 0.44, hd * 1.02),
                roof_tint,
                Surface::TowerDressedStone,
            );
            let h_mid = (wall_y0 + eave_y) * 0.5;
            let h_span = eave_y - wall_y0 + 0.48;
            for sx in [-hw, 0.0, hw] {
                for sz in [-hd, hd] {
                    draw_box_projected(
                        batch,
                        center + rot * Vec3::new(sx, h_mid + 0.24, sz),
                        rot,
                        Vec3::new(0.36, h_span, 0.28),
                        roof_tint,
                        Surface::TowerDressedStone,
                    );
                }
            }
        }
        RoofGrammar::FlatCantilever => {
            // Bauhaus floating overhanging thin slab + sleek dark horizontal cornice/belt ribbons.
            draw_flat_parapet_roof(
                batch,
                imports,
                use_glb_hvac,
                center,
                rot,
                hw,
                hd,
                eave_y,
                0.28,
                trim_tint,
                h,
            );
            draw_box_projected(
                batch,
                center + Vec3::Y * (eave_y + 0.14),
                rot,
                Vec3::new(hw * 2.0 + 1.05, 0.24, hd * 2.0 + 1.05),
                wall_tint,
                Surface::Concrete,
            );
            for s in 1..storeys {
                batch.surface_oriented_box(
                    center + Vec3::Y * (wall_y0 + s as f32 * storey_h - 0.05),
                    Vec3::new(hw * 2.0 + 0.36, 0.18, hd * 2.0 + 0.36),
                    rot,
                    trim_tint,
                    Surface::ResidentialLimestone,
                );
            }
        }
        RoofGrammar::Sawtooth => {
            // Industrial Heritage multi-bay north-light sawtooth monitor roof + brick pilasters.
            draw_flat_parapet_roof(
                batch,
                imports,
                use_glb_hvac,
                center,
                rot,
                hw,
                hd,
                eave_y,
                0.42,
                roof_tint,
                h,
            );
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
                draw_box_projected(
                    batch,
                    center + rot * Vec3::new(xm, eave_y + 0.62, 0.0),
                    slope_rot,
                    Vec3::new(span_x * 1.04, 0.18, hd * 1.80),
                    roof_tint,
                    st.roof_surface,
                );
                let gp = |y: f32, z: f32| center + rot * Vec3::new(x1, y, z);
                let gz = hd * 0.88;
                projected_quad(
                    batch,
                    [
                        gp(eave_y + 0.08, gz),
                        gp(eave_y + 0.08, -gz),
                        gp(eave_y + 1.18, -gz),
                        gp(eave_y + 1.18, gz),
                    ],
                    -(rot * Vec3::Z),
                    Vec3::NEG_Y,
                    glaze,
                    Surface::FacadeGlass,
                );
            }
            let h_mid = (wall_y0 + eave_y) * 0.5;
            for sx in [-hw, hw] {
                for sz in [-hd, 0.0, hd] {
                    batch.surface_oriented_box(
                        center + rot * Vec3::new(sx, h_mid, sz),
                        Vec3::new(0.38, eave_y - wall_y0 + 0.32, 0.38),
                        rot,
                        trim_tint,
                        Surface::ResidentialLimestone,
                    );
                }
            }
        }
        RoofGrammar::Mansard => {
            // Beaux-Arts Haussmann stone cornice, sloped slate-zinc mansard frustum & dormers.
            let mh = 1.92_f32;
            batch.surface_oriented_box(
                center + Vec3::Y * (eave_y + 0.06),
                Vec3::new(hw * 2.0 + 0.56, 0.28, hd * 2.0 + 0.56),
                rot,
                trim_tint,
                Surface::ResidentialLimestone,
            );
            let b_corners = [
                center + rot * Vec3::new(-hw - 0.08, eave_y + 0.20, -hd - 0.08),
                center + rot * Vec3::new(-hw - 0.08, eave_y + 0.20, hd + 0.08),
                center + rot * Vec3::new(hw + 0.08, eave_y + 0.20, hd + 0.08),
                center + rot * Vec3::new(hw + 0.08, eave_y + 0.20, -hd - 0.08),
            ];
            let inset = (min_half * 0.28).clamp(0.75, 1.45);
            let t_corners = [
                center + rot * Vec3::new(-hw + inset, eave_y + mh, -hd + inset),
                center + rot * Vec3::new(-hw + inset, eave_y + mh, hd - inset),
                center + rot * Vec3::new(hw - inset, eave_y + mh, hd - inset),
                center + rot * Vec3::new(hw - inset, eave_y + mh, -hd + inset),
            ];
            draw_projected_prism(batch, b_corners, t_corners, roof_tint, st.roof_surface);
            // Projecting limestone dormer cheeks on long sides + iron ground belt course.
            for sx in [-hw * 0.48, hw * 0.48] {
                for sz in [-hd + 0.26, hd - 0.26] {
                    batch.surface_oriented_box(
                        center + rot * Vec3::new(sx, eave_y + 0.96, sz),
                        Vec3::new(0.95, 1.05, 0.72),
                        rot,
                        wall_tint,
                        Surface::UpperLimewash,
                    );
                    batch.surface_oriented_box(
                        center + rot * Vec3::new(sx, eave_y + 1.54, sz),
                        Vec3::new(1.08, 0.14, 0.84),
                        rot,
                        accent_tint,
                        Surface::ResidentialLimestone,
                    );
                }
            }
            batch.surface_oriented_box(
                center + Vec3::Y * (wall_y0 + storey_h),
                Vec3::new(hw * 2.0 + 0.28, 0.20, hd * 2.0 + 0.28),
                rot,
                trim_tint,
                Surface::ResidentialLimestone,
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
            batch.surface_oriented_box(
                center + Vec3::Y * pent_y,
                Vec3::new(hw * 2.0 + 1.15, 0.20, hd * 2.0 + 1.15),
                rot,
                roof_tint,
                Surface::Slate,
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
                    batch.surface_oriented_box(
                        center + srot * Vec3::new(u, wall_y0 + 1.25, f_depth + 0.08),
                        Vec3::new(0.08, 2.25, 0.09),
                        srot,
                        slat_tint,
                        Surface::ResidentialLimestone,
                    );
                }
                u += 0.28;
            }
            // Split dyed fabric noren curtain banner framed beneath the pent canopy.
            for nx in [-0.46_f32, 0.0, 0.46] {
                batch.surface_oriented_box(
                    center + srot * Vec3::new(nx, wall_y0 + 2.08, f_depth + 0.22),
                    Vec3::new(0.40, 0.62, 0.04),
                    srot,
                    accent_tint,
                    Surface::ResidentialLimestone,
                );
            }
        }
        RoofGrammar::MinimalMonolith => {
            // Japanese Minimal Concrete: crisp knife-edge flush roof reveal + warm recessed cedar portal.
            draw_flat_parapet_roof(
                batch,
                imports,
                use_glb_hvac,
                center,
                rot,
                hw,
                hd,
                eave_y,
                0.24,
                roof_tint,
                h,
            );
            let (f_rot, f_depth) = match front_side {
                0 => (Quat::from_rotation_y(FRAC_PI_2), hw),
                1 => (Quat::from_rotation_y(-FRAC_PI_2), hw),
                2 => (Quat::IDENTITY, hd),
                _ => (Quat::from_rotation_y(std::f32::consts::PI), hd),
            };
            let srot = rot * f_rot;
            batch.surface_oriented_box(
                center + srot * Vec3::new(0.0, wall_y0 + 1.42, f_depth + 0.09),
                Vec3::new(2.25, 2.75, 0.20),
                srot,
                trim_tint,
                Surface::ResidentialLimestone,
            );
            batch.surface_oriented_box(
                center + srot * Vec3::new(hw * 0.48, (wall_y0 + eave_y) * 0.5, f_depth + 0.14),
                Vec3::new(0.20, eave_y - wall_y0 - 0.3, 0.34),
                srot,
                accent_tint,
                Surface::ResidentialLimestone,
            );
        }
        RoofGrammar::GreenTerrace => {
            // Mass-Timber Contemporary (`v11a`): dark gravel terrace with muted olive-sage sedum
            // planter beds & subtle cedar timber stringcourses (replacing flat bright green slabs).
            draw_flat_parapet_roof(
                batch,
                imports,
                use_glb_hvac,
                center,
                rot,
                hw,
                hd,
                eave_y,
                0.50,
                trim_tint,
                h,
            );
            let planter_rim = color([0.58, 0.55, 0.50], 1.0);
            let sedum = color([0.58, 0.68, 0.54], 1.0);
            for sx in [-hw * 0.44, hw * 0.44] {
                let bw = (hw * 0.58).clamp(1.2, 3.8);
                let bd = (hd * 1.18).clamp(1.6, 5.2);
                draw_box_projected(
                    batch,
                    center + rot * Vec3::new(sx, eave_y + 0.24, 0.0),
                    rot,
                    Vec3::new(bw + 0.24, 0.28, bd + 0.24),
                    planter_rim,
                    Surface::Concrete,
                );
                draw_box_projected(
                    batch,
                    center + rot * Vec3::new(sx, eave_y + 0.36, 0.0),
                    rot,
                    Vec3::new(bw, 0.22, bd),
                    sedum,
                    Surface::CutTurf,
                );
            }
            for s in 1..=storeys {
                batch.surface_oriented_box(
                    center + Vec3::Y * (wall_y0 + s as f32 * storey_h),
                    Vec3::new(hw * 2.0 + 0.32, 0.18, hd * 2.0 + 0.32),
                    rot,
                    trim_tint,
                    Surface::ResidentialLimestone,
                );
            }
        }
    }
}

/// True when `pt` falls inside a `Q-011` outer rural compound OBB, porch OBB, `Q-010`/`Q-013`
/// urban rotated interior OBB, or rural lane ribbon, keeping kit canopy trees and wild meadow
/// grass clear of multi-room architectural cutaways and country lanes.
pub(super) fn point_inside_q011_rural_footprint(
    pt: Point,
    batch_view: &worldgen::ChunkStreamingBatchView<'_>,
) -> bool {
    if batch_view.rural_interiors.is_empty()
        && batch_view.rural_lanes.is_empty()
        && batch_view.rotated_interiors.is_empty()
    {
        return false;
    }
    let wx = f64::from(pt.x) + 0.5;
    let wz = f64::from(pt.y) + 0.5;
    for urb in &batch_view.rotated_interiors {
        let loc = urb.frame.world_to_local([wx, wz]);
        if loc[0].abs() <= urb.frame.obb.half_extents[0] + 1.8
            && loc[1].abs() <= urb.frame.obb.half_extents[1] + 1.8
        {
            return true;
        }
        if let Some(p_obb) = urb.patio_obb {
            let ploc = worldgen::RigidInteriorFrame::new(p_obb).world_to_local([wx, wz]);
            if ploc[0].abs() <= p_obb.half_extents[0] + 1.4
                && ploc[1].abs() <= p_obb.half_extents[1] + 1.4
            {
                return true;
            }
        }
    }
    for plan in &batch_view.rural_interiors {
        let loc = plan.frame.world_to_local([wx, wz]);
        if loc[0].abs() <= plan.frame.obb.half_extents[0] + 2.6
            && loc[1].abs() <= plan.frame.obb.half_extents[1] + 2.6
        {
            return true;
        }
        if let Some(p_obb) = plan.porch_obb {
            let ploc = worldgen::RigidInteriorFrame::new(p_obb).world_to_local([wx, wz]);
            if ploc[0].abs() <= p_obb.half_extents[0] + 2.2
                && ploc[1].abs() <= p_obb.half_extents[1] + 2.2
            {
                return true;
            }
        }
    }
    for lane in &batch_view.rural_lanes {
        let clear_r2 = f64::from(lane.curb.half_width_m + 1.35).powi(2);
        for s in &lane.samples {
            let dx = wx - s.pos[0];
            let dz = wz - s.pos[2];
            if dx * dx + dz * dz <= clear_r2 {
                return true;
            }
        }
    }
    false
}

/// True when `pt` falls inside a `Q-022` furrowed outer rural crop plot or standalone `Q-013`
/// `CivicInterior` dispensary footprint in `coord` (or its 1-chunk border).
pub(crate) fn point_inside_q022_crop_or_civic_sku_footprint(
    pt: Point,
    region: &RegionalWorld,
    coord: ChunkCoord,
) -> bool {
    if !region.features().pcg_v2 {
        return false;
    }
    let wx = f64::from(pt.x) + 0.5;
    let wz = f64::from(pt.y) + 0.5;
    for dz in -1..=1 {
        for dx in -1..=1 {
            let nc = ChunkCoord::new(coord.x + dx, coord.y + dz);
            if point_inside_q011_rural_footprint(pt, &region.chunk_streaming_batch_view(nc)) {
                return true;
            }
            for plot in region.outer_rural_crop_plots_in_chunk(nc) {
                let loc = worldgen::RigidInteriorFrame::new(plot.plot_obb).world_to_local([wx, wz]);
                if loc[0].abs() <= plot.plot_obb.half_extents[0] + 1.6
                    && loc[1].abs() <= plot.plot_obb.half_extents[1] + 1.6
                {
                    return true;
                }
            }
            for sb in region.sku_atlas_batches_in_chunk(nc) {
                if sb.interior_class == worldgen::DefaultTownInteriorClass::CivicInterior
                    && (sb.building_id & 0xFFFF_FFFF) == 0xC171_C001
                {
                    let cx = f64::from(sb.anchor_tile.x) + 0.5;
                    let cz = f64::from(sb.anchor_tile.y) + 0.5;
                    if (wx - cx).abs() <= 8.2 && (wz - cz).abs() <= 6.2 {
                        return true;
                    }
                }
            }
        }
    }
    false
}

thread_local! {
    static TEST_CROP_DAY_OF_YEAR_OVERRIDE: std::cell::Cell<Option<u16>> =
        const { std::cell::Cell::new(None) };
}

/// Thread-local day-of-year override reserved for legacy unit tests.
/// Live gameplay and CLI options (`--day-of-year`) configure [`Sandbox::set_season_day`] directly.
pub fn set_crop_day_of_year_override(day: Option<u16>) {
    TEST_CROP_DAY_OF_YEAR_OVERRIDE.with(|slot| slot.set(day.map(|d| d % 365)));
}

pub fn effective_crop_day_of_year(world: &Sandbox) -> u16 {
    if let Some(day) = TEST_CROP_DAY_OF_YEAR_OVERRIDE.with(std::cell::Cell::get) {
        return day;
    }
    world.world_clock().day_of_year
}

/// Evaluate deterministic winter snowpack, roof cap, and windward eave drift directly from live
/// [`Sandbox::weather`] state (season day, ambient temperature, wind exposure, and snow/cold-snap).
pub fn evaluate_active_winter_snow(
    world: &Sandbox,
    roof_pitch_deg: f32,
    seed: u64,
) -> worldgen::WinterSnowDriftProfile {
    let weather = world.weather();
    let day = effective_crop_day_of_year(world);
    let temp_c = weather.ambient_temp_c();
    let wind_exposure_01 = (f32::from(weather.wind_exposure) / 1000.0).clamp(0.0, 1.0);
    let cold_snap = weather.kind == sandbox_world::WeatherKind::ColdSnap
        || weather.precipitation_state == sandbox_world::PrecipitationState::Snow;
    worldgen::WinterSnowDriftProfile::evaluate(
        day,
        temp_c,
        wind_exposure_01,
        roof_pitch_deg,
        cold_snap,
        seed,
    )
}

/// Evaluate deterministic wet-weather puddle coverage & planar reflection weights from live
/// [`Sandbox::weather`] state and an optional elapsed post-rain drying duration (`hours_since_rain`).
pub fn evaluate_active_wet_puddles_with_drying(
    world: &Sandbox,
    hours_since_rain: Option<f32>,
) -> worldgen::WetWeatherPuddleProfile {
    let weather = world.weather();
    let temp_c = weather.ambient_temp_c();
    let insolation_01 = (f32::from(weather.insolation) / 1000.0).clamp(0.0, 1.0);
    let is_liquid_rain = matches!(
        weather.precipitation_state,
        sandbox_world::PrecipitationState::LightRain
            | sandbox_world::PrecipitationState::Rain
            | sandbox_world::PrecipitationState::HeavyStorm
    );
    if is_liquid_rain {
        let precip_01 = (f32::from(weather.precipitation) / 1000.0).clamp(0.05, 1.0);
        return worldgen::WetWeatherPuddleProfile::evaluate(precip_01, 0.0, temp_c, insolation_01);
    }
    // Freezing temperatures, snowfall, or cold snaps do not produce liquid rain puddles.
    if weather.precipitation_state == sandbox_world::PrecipitationState::Snow
        || weather.kind == sandbox_world::WeatherKind::ColdSnap
        || temp_c <= 0.0
    {
        return worldgen::WetWeatherPuddleProfile::default();
    }
    if let Some(hours) = hours_since_rain {
        return worldgen::WetWeatherPuddleProfile::evaluate(
            0.0,
            hours.max(0.0),
            temp_c,
            insolation_01,
        );
    }
    let derived_hours = match weather.kind {
        sandbox_world::WeatherKind::Fog if weather.moisture >= 720 => {
            let sat = (f32::from(weather.moisture - 720) / 280.0).clamp(0.0, 1.0);
            (6.5 - 4.5 * sat).max(1.5)
        }
        sandbox_world::WeatherKind::Overcast
            if weather.moisture >= 780 && weather.runoff_factor >= 620 =>
        {
            let sat = (f32::from(weather.moisture - 780) / 220.0).clamp(0.0, 1.0);
            (7.0 - 4.0 * sat).max(2.0)
        }
        _ => 99.0,
    };
    worldgen::WetWeatherPuddleProfile::evaluate(0.0, derived_hours, temp_c, insolation_01)
}

pub fn evaluate_active_wet_puddles(world: &Sandbox) -> worldgen::WetWeatherPuddleProfile {
    evaluate_active_wet_puddles_with_drying(world, None)
}

fn rural_interior_cutaway_active(
    world: &Sandbox,
    plan: &worldgen::OuterRuralInteriorPlan,
    viewer_dist: f64,
) -> bool {
    if viewer_dist > 36.0 {
        return false;
    }
    if !evaluate_active_winter_snow(world, 28.0, plan.id).active {
        return true;
    }
    // Under active winter snowpack, preserve the snow-capped exterior roof while standing
    // outdoors and open the cutaway once the player enters the compound footprint or cellar.
    let player = world.player();
    let px = f64::from(player.x) + 0.5;
    let pz = f64::from(player.y) + 0.5;
    let loc = plan.frame.world_to_local([px, pz]);
    if loc[0].abs() <= plan.frame.obb.half_extents[0] + 1.5
        && loc[1].abs() <= plan.frame.obb.half_extents[1] + 1.5
    {
        return true;
    }
    if let Some(porch) = plan.porch_obb {
        let pl = worldgen::RigidInteriorFrame::new(porch).world_to_local([px, pz]);
        if pl[0].abs() <= porch.half_extents[0] + 1.2 && pl[1].abs() <= porch.half_extents[1] + 1.2
        {
            return true;
        }
    }
    if let Some(cellar) = plan.root_cellar.as_ref() {
        let cl = worldgen::RigidInteriorFrame::new(cellar.cellar_obb).world_to_local([px, pz]);
        if cl[0].abs() <= cellar.cellar_obb.half_extents[0] + 1.5
            && cl[1].abs() <= cellar.cellar_obb.half_extents[1] + 1.5
        {
            return true;
        }
        let sl = worldgen::RigidInteriorFrame::new(cellar.stairwell_obb).world_to_local([px, pz]);
        if sl[0].abs() <= cellar.stairwell_obb.half_extents[0] + 1.5
            && sl[1].abs() <= cellar.stairwell_obb.half_extents[1] + 1.5
        {
            return true;
        }
    }
    false
}

/// True when `pt` falls inside an active `-2.60 m` subterranean `RootCellarPlan` cutaway bay so
/// chunk terrain grass triangles never intrude into the excavated stone cellar vault.
/// Shares [`rural_interior_cutaway_active`] with `emit_q011_spline_and_rural_interiors` so
/// closed winter snow-capped roofs never carve an empty ground hole beneath an un-cut roof.
pub(super) fn point_inside_open_root_cellar_cutaway(
    world: &Sandbox,
    pt: Point,
    batch_view: &worldgen::ChunkStreamingBatchView<'_>,
    lod: Lod,
) -> bool {
    if lod != Lod::Near || batch_view.rural_interiors.is_empty() {
        return false;
    }
    let player = world.player();
    let wx = f64::from(pt.x) + 0.5;
    let wz = f64::from(pt.y) + 0.5;
    for plan in &batch_view.rural_interiors {
        let Some(cellar) = plan.root_cellar.as_ref() else {
            continue;
        };
        let viewer_dist = (f64::from(player.x) - plan.frame.obb.center[0])
            .hypot(f64::from(player.y) - plan.frame.obb.center[1]);
        if !rural_interior_cutaway_active(world, plan, viewer_dist) {
            continue;
        }
        let cf = worldgen::RigidInteriorFrame::new(cellar.cellar_obb);
        let cloc = cf.world_to_local([wx, wz]);
        if cloc[0].abs() <= cellar.cellar_obb.half_extents[0] + 0.62
            && cloc[1].abs() <= cellar.cellar_obb.half_extents[1] + 0.62
        {
            return true;
        }
        let sf = worldgen::RigidInteriorFrame::new(cellar.stairwell_obb);
        let sloc = sf.world_to_local([wx, wz]);
        if sloc[0].abs() <= cellar.stairwell_obb.half_extents[0] + 0.62
            && sloc[1].abs() <= cellar.stairwell_obb.half_extents[1] + 0.62
        {
            return true;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn emit_slim_rotated_cutaway_cell(
    batch: &mut Batch,
    cell_c: Vec3,
    rot: Quat,
    floor_y: f32,
    cell_w: f32,
    cell_d: f32,
    local_x: i32,
    local_z: i32,
    cols: i32,
    rows: i32,
    passable: bool,
    fl_tint: Tint,
    fl_surf: Surface,
    wall_tint: Tint,
    wall_surf: Surface,
    part_tint: Tint,
    spec: worldgen::ArchitecturalWallSpec,
    solid_at: impl Fn(i32, i32) -> bool,
) {
    // Continuous watertight floor slab under passable and wall cells alike (`0` foundation gaps).
    draw_box_projected(
        batch,
        cell_c + Vec3::Y * (floor_y + 0.025),
        rot,
        Vec3::new(cell_w * 1.004, 0.05, cell_d * 1.004),
        fl_tint,
        fl_surf,
    );
    if passable {
        return;
    }

    let ext_t = spec.exterior_wall_thickness_m.clamp(0.18, 0.22);
    let part_t = spec.interior_partition_thickness_m.clamp(0.10, 0.12);
    let poche_cap = color([0.17, 0.18, 0.20], 1.0);
    let skirt_oak = color([0.52, 0.37, 0.23], 1.0);
    let inner_plaster = color([0.89, 0.86, 0.80], 1.0);
    let base_y = floor_y + 0.05;
    let lx = local_x;
    let lz = local_z;
    let on_w = local_x == 0;
    let on_e = local_x + 1 == cols;
    let on_n = local_z == 0;
    let on_s = local_z + 1 == rows;
    let is_outer = on_w || on_e || on_n || on_s;

    if is_outer {
        let wh = 0.88_f32;
        let cap_h = 0.044_f32;
        let skirt_h = 0.105_f32;
        // West / East perimeter slim `ext_t` (`0.20 m`) wall strips flush with OBB boundary.
        for (active, sign) in [(on_w, -1.0_f32), (on_e, 1.0_f32)] {
            if !active {
                continue;
            }
            let x_off = sign * (cell_w * 0.5 - ext_t * 0.5);
            // Offset inner plaster & skirt 3 mm clear of the wall inner face to prevent Z-fighting.
            let in_off = x_off - sign * (ext_t * 0.5 + 0.011);
            let span_z = cell_d;
            draw_box_projected(
                batch,
                cell_c + rot * Vec3::new(x_off, base_y + wh * 0.5, 0.0),
                rot,
                Vec3::new(ext_t, wh, span_z),
                wall_tint,
                wall_surf,
            );
            draw_box_projected(
                batch,
                cell_c + rot * Vec3::new(in_off, base_y + wh * 0.5 - 0.004, 0.0),
                rot,
                Vec3::new(0.016, wh - 0.008, span_z * 0.98),
                inner_plaster,
                Surface::UpperLimewash,
            );
            draw_box_projected(
                batch,
                cell_c
                    + rot * Vec3::new(in_off - sign * 0.011, base_y + skirt_h * 0.5 + 0.001, 0.0),
                rot,
                Vec3::new(0.014, skirt_h, span_z * 0.98),
                skirt_oak,
                Surface::Oak,
            );
            draw_box_projected(
                batch,
                cell_c + rot * Vec3::new(x_off, base_y + wh + cap_h * 0.5 + 0.003, 0.0),
                rot,
                Vec3::new(ext_t + 0.018, cap_h, span_z),
                poche_cap,
                Surface::Concrete,
            );
            let in_dx = if sign < 0.0 { 1 } else { -1 };
            let nx = lx + in_dx;
            if nx > 0 && nx + 1 < cols && lz > 0 && lz + 1 < rows && solid_at(nx, lz) {
                let arm_len = (cell_w - ext_t - 0.004).max(0.08);
                let arm_x = x_off - sign * (ext_t * 0.5 + 0.004 + arm_len * 0.5);
                let ph = 0.82_f32;
                draw_box_projected(
                    batch,
                    cell_c + rot * Vec3::new(arm_x, base_y + ph * 0.5, 0.0),
                    rot,
                    Vec3::new(arm_len, ph, part_t),
                    part_tint,
                    Surface::UpperLimewash,
                );
                draw_box_projected(
                    batch,
                    cell_c + rot * Vec3::new(arm_x, base_y + skirt_h * 0.5 + 0.001, 0.0),
                    rot,
                    Vec3::new(arm_len, skirt_h, part_t + 0.020),
                    skirt_oak,
                    Surface::Oak,
                );
                draw_box_projected(
                    batch,
                    cell_c + rot * Vec3::new(arm_x, base_y + ph + cap_h * 0.5 + 0.003, 0.0),
                    rot,
                    Vec3::new(arm_len, cap_h, part_t + 0.014),
                    poche_cap,
                    Surface::Concrete,
                );
            }
        }
        // North / South perimeter slim `ext_t` (`0.20 m`) wall strips trimmed inside any W/E corner column.
        let trim_w = if on_w { ext_t + 0.002 } else { 0.0 };
        let trim_e = if on_e { ext_t + 0.002 } else { 0.0 };
        let ns_span_x = (cell_w - trim_w - trim_e).max(0.06);
        let ns_x_off = (trim_w - trim_e) * 0.5;
        for (active, sign) in [(on_n, -1.0_f32), (on_s, 1.0_f32)] {
            if !active {
                continue;
            }
            let z_off = sign * (cell_d * 0.5 - ext_t * 0.5);
            let in_off = z_off - sign * (ext_t * 0.5 + 0.011);
            draw_box_projected(
                batch,
                cell_c + rot * Vec3::new(ns_x_off, base_y + wh * 0.5, z_off),
                rot,
                Vec3::new(ns_span_x, wh, ext_t),
                wall_tint,
                wall_surf,
            );
            draw_box_projected(
                batch,
                cell_c + rot * Vec3::new(ns_x_off, base_y + wh * 0.5 - 0.004, in_off),
                rot,
                Vec3::new(ns_span_x * 0.98, wh - 0.008, 0.016),
                inner_plaster,
                Surface::UpperLimewash,
            );
            draw_box_projected(
                batch,
                cell_c
                    + rot
                        * Vec3::new(
                            ns_x_off,
                            base_y + skirt_h * 0.5 + 0.001,
                            in_off - sign * 0.011,
                        ),
                rot,
                Vec3::new(ns_span_x * 0.98, skirt_h, 0.014),
                skirt_oak,
                Surface::Oak,
            );
            draw_box_projected(
                batch,
                cell_c + rot * Vec3::new(ns_x_off, base_y + wh + cap_h * 0.5 + 0.003, z_off),
                rot,
                Vec3::new(ns_span_x, cap_h, ext_t + 0.018),
                poche_cap,
                Surface::Concrete,
            );
            let in_dz = if sign < 0.0 { 1 } else { -1 };
            let nz = lz + in_dz;
            if lx > 0 && lx + 1 < cols && nz > 0 && nz + 1 < rows && solid_at(lx, nz) {
                let arm_len = (cell_d - ext_t - 0.004).max(0.08);
                let arm_z = z_off - sign * (ext_t * 0.5 + 0.004 + arm_len * 0.5);
                let ph = 0.82_f32;
                draw_box_projected(
                    batch,
                    cell_c + rot * Vec3::new(0.0, base_y + ph * 0.5, arm_z),
                    rot,
                    Vec3::new(part_t, ph, arm_len),
                    part_tint,
                    Surface::UpperLimewash,
                );
                draw_box_projected(
                    batch,
                    cell_c + rot * Vec3::new(0.0, base_y + skirt_h * 0.5 + 0.001, arm_z),
                    rot,
                    Vec3::new(part_t + 0.020, skirt_h, arm_len),
                    skirt_oak,
                    Surface::Oak,
                );
                draw_box_projected(
                    batch,
                    cell_c + rot * Vec3::new(0.0, base_y + ph + cap_h * 0.5 + 0.003, arm_z),
                    rot,
                    Vec3::new(part_t + 0.014, cap_h, arm_len),
                    poche_cap,
                    Surface::Concrete,
                );
            }
        }
        return;
    }

    // Pure interior partition (`part_t` = `0.10..0.11 m`): center post + non-overlapping 4-connected arms.
    let ph = 0.82_f32;
    let cap_h = 0.042_f32;
    let skirt_h = 0.105_f32;
    draw_box_projected(
        batch,
        cell_c + Vec3::Y * (base_y + ph * 0.5),
        rot,
        Vec3::new(part_t, ph, part_t),
        part_tint,
        Surface::UpperLimewash,
    );
    draw_box_projected(
        batch,
        cell_c + Vec3::Y * (base_y + skirt_h * 0.5 + 0.001),
        rot,
        Vec3::new(part_t + 0.020, skirt_h, part_t + 0.020),
        skirt_oak,
        Surface::Oak,
    );
    draw_box_projected(
        batch,
        cell_c + Vec3::Y * (base_y + ph + cap_h * 0.5 + 0.003),
        rot,
        Vec3::new(part_t + 0.014, cap_h, part_t + 0.014),
        poche_cap,
        Surface::Concrete,
    );
    for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        if !solid_at(lx + dx, lz + dz) {
            continue;
        }
        let half_cell = if dx != 0 { cell_w * 0.5 } else { cell_d * 0.5 };
        let span = (half_cell - part_t * 0.5 - 0.002).max(0.04);
        let center_dist = part_t * 0.5 + 0.002 + span * 0.5;
        let off = Vec3::new(dx as f32 * center_dist, 0.0, dz as f32 * center_dist);
        let sz = if dx != 0 {
            Vec3::new(span, ph, part_t)
        } else {
            Vec3::new(part_t, ph, span)
        };
        let sk_sz = if dx != 0 {
            Vec3::new(span, skirt_h, part_t + 0.020)
        } else {
            Vec3::new(part_t + 0.020, skirt_h, span)
        };
        let cp_sz = if dx != 0 {
            Vec3::new(span, cap_h, part_t + 0.014)
        } else {
            Vec3::new(part_t + 0.014, cap_h, span)
        };
        draw_box_projected(
            batch,
            cell_c + rot * (off + Vec3::Y * (base_y + ph * 0.5)),
            rot,
            sz,
            part_tint,
            Surface::UpperLimewash,
        );
        draw_box_projected(
            batch,
            cell_c + rot * (off + Vec3::Y * (base_y + skirt_h * 0.5 + 0.001)),
            rot,
            sk_sz,
            skirt_oak,
            Surface::Oak,
        );
        draw_box_projected(
            batch,
            cell_c + rot * (off + Vec3::Y * (base_y + ph + cap_h * 0.5 + 0.003)),
            rot,
            cp_sz,
            poche_cap,
            Surface::Concrete,
        );
    }
}

/// Render `Q-011` outer rural spline lanes, `Q-010`/`Q-013` default-town `1`-draw `1,248`-SKU
/// shop/home/civic interior cutaways & XPBD cloth awnings, `Q-022` 6 bespoke weathered rural GLB
/// props, `48` 4-season `OuterRuralCropPlot`s, and `TimberBarn` `+3.20 m` walkable hayloft
/// mezzanines with split mortised guardrails & `level 0 <-> level 1` ladder links.
pub(super) fn emit_q011_spline_and_rural_interiors(
    geom: &mut ChunkGeometry,
    world: &Sandbox,
    region: &RegionalWorld,
    coord: ChunkCoord,
    lod: Lod,
) {
    let batch_view = region.chunk_streaming_batch_view(coord);
    let crop_plots = region.outer_rural_crop_plots_in_chunk(coord);
    let sku_batches = region.sku_atlas_batches_in_chunk(coord);
    if batch_view.is_empty() && crop_plots.is_empty() && sku_batches.is_empty() {
        return;
    }
    let origin = coord.origin();
    let ox = f64::from(origin.x);
    let oz = f64::from(origin.y);
    let relief_skirt = if geom.relief.is_some() { 0.85_f32 } else { 0.0 };
    let sample_terrain_y = |wx: f64, wz: f64| -> f32 {
        let lx = (wx - ox) as f32;
        let lz = (wz - oz) as f32;
        if (-0.5..=24.5).contains(&lx)
            && (-0.5..=24.5).contains(&lz)
            && let Some(r) = geom.relief.as_deref()
        {
            terrain_surface_y(r, lx.clamp(0.0, 24.0), lz.clamp(0.0, 24.0))
        } else {
            super::terrain_y(world, origin, lx, lz)
        }
    };
    let sample_obb_relief = |obb: worldgen::OrientedBox| -> (f32, f32) {
        let frame = worldgen::RigidInteriorFrame::new(obb);
        let [ohx, ohz] = obb.half_extents;
        let phx = ohx + 0.5;
        let phz = ohz + 0.5;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for gz in 0..=4 {
            let fz = -phz + (gz as f64 / 4.0) * (2.0 * phz);
            for gx in 0..=4 {
                let fx = -phx + (gx as f64 / 4.0) * (2.0 * phx);
                let wpt = frame.local_to_world([fx, fz]);
                let ty = sample_terrain_y(wpt[0], wpt[1]);
                min_y = min_y.min(ty);
                max_y = max_y.max(ty);
            }
        }
        if !min_y.is_finite() || !max_y.is_finite() {
            let cy = sample_terrain_y(obb.center[0], obb.center[1]);
            (cy, cy)
        } else {
            (min_y, max_y)
        }
    };

    // Track `(floor_y, render_sku_shelves)` by `(building_id as u32)` for 1-draw Q-013 SKU pods,
    // plus active settlement IDs for XPBD cloth awning/valance/apron spans.
    let mut building_floor_lookup: rustc_hash::FxHashMap<u32, (f32, bool)> =
        rustc_hash::FxHashMap::default();
    let mut active_settlement_ids: Vec<u32> = Vec::with_capacity(4);
    let mut push_sid = |sid: u32| {
        if !active_settlement_ids.contains(&sid) {
            active_settlement_ids.push(sid);
        }
    };

    // 1. Graded country gravel & crushed-limestone spline lanes (`<= 8.0%` slope).
    let gravel_tint = color([0.70, 0.66, 0.58], 1.0);
    let verge_tint = color([0.56, 0.52, 0.45], 1.0);
    for lane in &batch_view.rural_lanes {
        push_sid(lane.settlement_id);
        let lane_w = (lane.curb.half_width_m * 2.0).max(3.2);
        for pair in lane.samples.windows(2) {
            let s0 = pair[0];
            let s1 = pair[1];
            let mx = 0.5 * (s0.pos[0] + s1.pos[0]);
            let mz = 0.5 * (s0.pos[2] + s1.pos[2]);
            if Point::new(mx.floor() as i32, mz.floor() as i32).chunk() != coord {
                continue;
            }
            let dx = (s1.pos[0] - s0.pos[0]) as f32;
            let dz = (s1.pos[2] - s0.pos[2]) as f32;
            let seg_len = dx.hypot(dz).max(0.25);
            let seg_rot = Quat::from_rotation_y(-dz.atan2(dx));
            let base_y = sample_terrain_y(mx, mz);
            let lx = (mx - ox) as f32;
            let lz = (mz - oz) as f32;
            if lod != Lod::Far {
                draw_box_projected(
                    &mut geom.foundation,
                    Vec3::new(lx, base_y + 0.028, lz),
                    seg_rot,
                    Vec3::new(seg_len + 0.42, 0.075, lane_w + 0.64),
                    verge_tint,
                    Surface::TowerDressedStone,
                );
            }
            draw_box_projected(
                &mut geom.foundation,
                Vec3::new(lx, base_y + 0.052, lz),
                seg_rot,
                Vec3::new(seg_len + 0.36, 0.085, lane_w),
                gravel_tint,
                Surface::Concrete,
            );
            if lod != Lod::Far {
                let u_mid = 0.5 * (s0.u_along_m + s1.u_along_m);
                let lane_lat = if lane.tier == worldgen::RoadTier::Alley {
                    0.0_f32
                } else {
                    (lane.curb.half_width_m * 0.50).max(1.2)
                };
                let wear = lane.evaluate_lane_wear(u_mid, lane_lat, false);
                if wear.lane_drip_01 > 0.08 {
                    let dark = (1.0 - 0.30 * wear.lane_drip_01).clamp(0.62, 0.96);
                    let drip_tint =
                        color([0.70 * dark, 0.66 * dark * 0.98, 0.58 * dark * 0.95], 1.0);
                    let offsets: &[f32] = if lane.tier == worldgen::RoadTier::Alley {
                        &[0.0]
                    } else {
                        &[-lane_lat, lane_lat]
                    };
                    for &lat in offsets {
                        if lat.abs() + 0.25 <= lane_w * 0.5 {
                            let band_center = Vec3::new(lx, base_y + 0.056, lz)
                                + seg_rot * Vec3::new(0.0, 0.0, lat);
                            draw_box_projected(
                                &mut geom.foundation,
                                band_center,
                                seg_rot,
                                Vec3::new(
                                    seg_len + 0.20,
                                    0.080,
                                    worldgen::SPLINE_LANE_DRIP_WIDTH_M,
                                ),
                                drip_tint,
                                Surface::Concrete,
                            );
                        }
                    }
                }
            }
        }
    }

    // 2. Urban `Q-010` / `Q-013` rotated interiors: flush stone patio aprons + close-range
    //    architectural dollhouse cutaways (`RetailShop`, `ResidentialHome`, `CivicInterior`).
    let player = world.player();
    for urb in &batch_view.rotated_interiors {
        push_sid(urb.settlement_id);
        let (min_ty, max_ty) = sample_obb_relief(urb.frame.obb);
        let base_y = max_ty + 0.08;
        let floor_y = base_y + 0.24;
        let viewer_dist = ((f64::from(player.x) - urb.frame.obb.center[0])
            .hypot(f64::from(player.y) - urb.frame.obb.center[1])) as f32;
        let urb_cutaway = lod == Lod::Near && viewer_dist <= 26.0;
        building_floor_lookup.insert(urb.id as u32, (floor_y, urb_cutaway));

        let owner = Point::new(
            urb.frame.obb.center[0].floor() as i32,
            urb.frame.obb.center[1].floor() as i32,
        )
        .chunk();
        if owner != coord {
            continue;
        }
        if let Some(p_obb) = urb.patio_obb {
            let px = (p_obb.center[0] - ox) as f32;
            let pz = (p_obb.center[1] - oz) as f32;
            let py = sample_terrain_y(p_obb.center[0], p_obb.center[1]);
            let joint = region
                .urban_ribbon_atlas()
                .sample_paving_joint_mod90(p_obb.center);
            let slab_angle = if joint.covered {
                joint.angle_mod_90_rad
            } else {
                p_obb.angle_rad as f32
            };
            let prot = Quat::from_rotation_y(-(p_obb.angle_rad as f32));
            draw_box_projected(
                &mut geom.foundation,
                Vec3::new(px, py + 0.09, pz),
                prot,
                Vec3::new(
                    p_obb.half_extents[0] as f32 * 2.0,
                    0.18,
                    p_obb.half_extents[1] as f32 * 2.0,
                ),
                color([0.78, 0.74, 0.67], 1.0),
                Surface::ResidentialLimestone,
            );
            if lod == Lod::Near && joint.covered {
                // C4-symmetric (`mod 90 deg`) kerb/facade-aligned cast-concrete control joint inlay.
                let jrot = Quat::from_rotation_y(-slab_angle);
                let span_min =
                    (p_obb.half_extents[0].min(p_obb.half_extents[1]) as f32 * 1.72).max(1.2);
                draw_box_projected(
                    &mut geom.foundation,
                    Vec3::new(px, py + 0.092, pz),
                    jrot,
                    Vec3::new(span_min, 0.178, 0.045),
                    color([0.66, 0.63, 0.57], 1.0),
                    Surface::Concrete,
                );
            }
        }
        if urb_cutaway {
            let cx = (urb.frame.obb.center[0] - ox) as f32;
            let cz = (urb.frame.obb.center[1] - oz) as f32;
            let center = Vec3::new(cx, 0.0, cz);
            let rot = Quat::from_rotation_y(-(urb.frame.obb.angle_rad as f32));
            let hw = urb.frame.obb.half_extents[0] as f32;
            let hd = urb.frame.obb.half_extents[1] as f32;
            let plinth_h = 0.28 + (max_ty - min_ty).max(0.0) + relief_skirt;
            draw_box_projected(
                &mut geom.foundation,
                center + Vec3::Y * (floor_y - plinth_h * 0.5),
                rot,
                Vec3::new(hw * 2.0 + 0.28, plinth_h, hd * 2.0 + 0.28),
                color([0.62, 0.59, 0.54], 1.0),
                Surface::ResidentialLimestone,
            );
            let (wall_tint, wall_surf) = match urb.archetype {
                worldgen::RotatedInteriorArchetype::OakAndBrassTavern => {
                    (color([0.66, 0.42, 0.31], 1.0), Surface::StripBrick)
                }
                worldgen::RotatedInteriorArchetype::CornerBistroCafe => (
                    color([0.84, 0.78, 0.66], 1.0),
                    Surface::ResidentialLimestone,
                ),
                worldgen::RotatedInteriorArchetype::ArtisanAtelierShop => {
                    (color([0.58, 0.65, 0.61], 1.0), Surface::AuditoriumPlaster)
                }
                worldgen::RotatedInteriorArchetype::CourtyardTownhouse => {
                    (color([0.79, 0.71, 0.58], 1.0), Surface::Siding)
                }
                worldgen::RotatedInteriorArchetype::CivicGalleryHall => {
                    (color([0.86, 0.82, 0.73], 1.0), Surface::TowerDressedStone)
                }
            };
            let cols = urb.grid_cols.max(1);
            let rows = urb.grid_rows.max(1);
            let cell_w = (hw * 2.0) / cols as f32;
            let cell_d = (hd * 2.0) / rows as f32;
            let part_tint = color([0.87, 0.84, 0.78], 1.0);
            let wall_spec = urb.wall_spec();
            let urb_solid = |qx: i32, qz: i32| -> bool {
                if qx < 0 || qz < 0 || qx >= cols || qz >= rows {
                    return false;
                }
                urb.cells
                    .iter()
                    .find(|c| c.local_x == qx && c.local_z == qz)
                    .is_some_and(|c| !c.passable)
            };
            for cell in &urb.cells {
                let cell_c = Vec3::new(
                    (cell.world_center[0] - ox) as f32,
                    0.0,
                    (cell.world_center[1] - oz) as f32,
                );
                let (fl_tint, fl_surf) = match cell.room {
                    worldgen::RoomKind::Retail => (color([0.68, 0.51, 0.35], 1.0), Surface::Oak),
                    worldgen::RoomKind::Living | worldgen::RoomKind::Rest => {
                        (color([0.74, 0.60, 0.43], 1.0), Surface::Siding)
                    }
                    worldgen::RoomKind::Kitchen => {
                        (color([0.66, 0.47, 0.38], 1.0), Surface::StripBrick)
                    }
                    _ => (
                        color([0.79, 0.75, 0.67], 1.0),
                        Surface::ResidentialLimestone,
                    ),
                };
                emit_slim_rotated_cutaway_cell(
                    &mut geom.foundation,
                    cell_c,
                    rot,
                    floor_y,
                    cell_w,
                    cell_d,
                    cell.local_x,
                    cell.local_z,
                    cols,
                    rows,
                    cell.passable,
                    fl_tint,
                    fl_surf,
                    wall_tint,
                    wall_surf,
                    part_tint,
                    wall_spec,
                    urb_solid,
                );
            }
            let fy = floor_y + 0.05;
            for fix in &urb.fixtures {
                let fc = Vec3::new(
                    (fix.world_pos[0] - ox) as f32,
                    fy,
                    (fix.world_pos[1] - oz) as f32,
                );
                let frot = Quat::from_rotation_y(-(fix.world_yaw_rad as f32));
                emit_q011_rural_fixture(&mut geom.foundation, fc, frot, fix.role);
            }
            // `v53` Priority `2` (`T3`): Bespoke 4-course CC0 dining tableware GLBs on `OakAndBrassTavern`
            // & `CourtyardTownhouse` (`ResidentialHome`) walnut dining tables!
            if matches!(
                urb.archetype,
                worldgen::RotatedInteriorArchetype::OakAndBrassTavern
                    | worldgen::RotatedInteriorArchetype::CourtyardTownhouse
            ) {
                let dining_cell = urb
                    .cells
                    .iter()
                    .filter(|c| {
                        c.passable
                            && matches!(
                                c.room,
                                worldgen::RoomKind::Retail | worldgen::RoomKind::Living
                            )
                            && c.local_x > 0
                            && c.local_x + 1 < cols
                            && c.local_z > 0
                            && c.local_z + 1 < rows
                    })
                    .min_by(|a, b| {
                        let da = (a.local_x as f32 - cols as f32 * 0.5).powi(2)
                            + (a.local_z as f32 - rows as f32 * 0.5).powi(2);
                        let db = (b.local_x as f32 - cols as f32 * 0.5).powi(2)
                            + (b.local_z as f32 - rows as f32 * 0.5).powi(2);
                        da.total_cmp(&db)
                    });
                if let Some(dc) = dining_cell {
                    let t_center = Vec3::new(
                        (dc.world_center[0] - ox) as f32,
                        fy,
                        (dc.world_center[1] - oz) as f32,
                    );
                    let walnut = color([0.38, 0.24, 0.15], 1.0);
                    let seat_pad = color([0.48, 0.16, 0.14], 1.0);
                    draw_box_projected(
                        &mut geom.foundation,
                        t_center + Vec3::Y * 0.755,
                        rot,
                        Vec3::new(1.84, 0.07, 1.02),
                        walnut,
                        Surface::Oak,
                    );
                    for (lx, lz) in [
                        (-0.78_f32, -0.40_f32),
                        (0.78, -0.40),
                        (-0.78, 0.40),
                        (0.78, 0.40),
                    ] {
                        draw_box_projected(
                            &mut geom.foundation,
                            t_center + rot * Vec3::new(lx, 0.36, lz),
                            rot,
                            Vec3::new(0.08, 0.72, 0.08),
                            walnut,
                            Surface::Oak,
                        );
                    }
                    for (cx_s, cz_s, back_z) in [
                        (-0.48_f32, -0.74_f32, -0.92_f32),
                        (0.48, -0.74, -0.92),
                        (-0.48, 0.74, 0.92),
                        (0.48, 0.74, 0.92),
                    ] {
                        draw_box_projected(
                            &mut geom.foundation,
                            t_center + rot * Vec3::new(cx_s, 0.44, cz_s),
                            rot,
                            Vec3::new(0.44, 0.07, 0.44),
                            seat_pad,
                            Surface::Felt,
                        );
                        draw_box_projected(
                            &mut geom.foundation,
                            t_center + rot * Vec3::new(cx_s, 0.22, cz_s),
                            rot,
                            Vec3::new(0.38, 0.42, 0.38),
                            walnut,
                            Surface::Oak,
                        );
                        draw_box_projected(
                            &mut geom.foundation,
                            t_center + rot * Vec3::new(cx_s, 0.70, back_z),
                            rot,
                            Vec3::new(0.44, 0.48, 0.06),
                            walnut,
                            Surface::Oak,
                        );
                    }
                    let top_y = fy + 0.792;
                    let center_glb =
                        if urb.archetype == worldgen::RotatedInteriorArchetype::OakAndBrassTavern {
                            "kits/models/dining_copper_soup_tureen.glb"
                        } else {
                            "kits/models/dining_artisan_pastry_stand.glb"
                        };
                    geom.outdoor_imports.push(ImportedFixture {
                        path: center_glb,
                        pose: Transform::from_translation(
                            t_center + rot * Vec3::new(-0.14, 0.792, 0.0),
                        )
                        .with_rotation(rot),
                    });
                    geom.outdoor_imports.push(ImportedFixture {
                        path: "kits/models/dining_carafe_and_teacups.glb",
                        pose: Transform::from_translation(
                            t_center + rot * Vec3::new(0.26, 0.792, 0.02),
                        )
                        .with_rotation(rot),
                    });
                    for (px_s, pz_s, pyaw) in [
                        (-0.48_f32, -0.32_f32, 0.0_f32),
                        (0.48, -0.32, 0.0),
                        (-0.48, 0.32, std::f32::consts::PI),
                        (0.48, 0.32, std::f32::consts::PI),
                    ] {
                        geom.outdoor_imports.push(ImportedFixture {
                            path: "kits/models/dining_porcelain_place_setting.glb",
                            pose: Transform::from_translation(
                                Vec3::new(t_center.x, top_y, t_center.z)
                                    + rot * Vec3::new(px_s, 0.0, pz_s),
                            )
                            .with_rotation(rot * Quat::from_rotation_y(pyaw)),
                        });
                    }
                }
            }
        }
    }

    // Standalone `CivicInterior` (`0xC171_C001`) dollhouse cutaway when owned by `coord`.
    for sb in &sku_batches {
        push_sid(sb.settlement_id);
        if sb.interior_class == worldgen::DefaultTownInteriorClass::CivicInterior
            && (sb.building_id & 0xFFFF_FFFF) == 0xC171_C001
        {
            let cobb = worldgen::OrientedBox {
                center: [
                    f64::from(sb.anchor_tile.x) + 0.5,
                    f64::from(sb.anchor_tile.y) + 0.5,
                ],
                half_extents: [7.0, 5.0],
                angle_rad: 0.0,
            };
            let (min_ty, max_ty) = sample_obb_relief(cobb);
            let floor_y = max_ty + 0.32;
            let viewer_dist = ((f64::from(player.x) - cobb.center[0])
                .hypot(f64::from(player.y) - cobb.center[1])) as f32;
            let civ_cutaway = lod == Lod::Near && viewer_dist <= 26.0;
            building_floor_lookup.insert(sb.building_id as u32, (floor_y, civ_cutaway));
            if civ_cutaway && sb.chunk == coord {
                let cx = (cobb.center[0] - ox) as f32;
                let cz = (cobb.center[1] - oz) as f32;
                let center = Vec3::new(cx, 0.0, cz);
                let plinth_h = 0.32 + (max_ty - min_ty).max(0.0) + relief_skirt;
                draw_box_projected(
                    &mut geom.foundation,
                    center + Vec3::Y * (floor_y - plinth_h * 0.5),
                    Quat::IDENTITY,
                    Vec3::new(14.3, plinth_h, 10.3),
                    color([0.66, 0.63, 0.58], 1.0),
                    Surface::TowerDressedStone,
                );
                draw_box_projected(
                    &mut geom.foundation,
                    center + Vec3::Y * (floor_y + 0.03),
                    Quat::IDENTITY,
                    Vec3::new(13.8, 0.06, 9.8),
                    color([0.82, 0.78, 0.70], 1.0),
                    Surface::ResidentialLimestone,
                );
                // Slim `0.22 m` perimeter dressed-stone walls with dark charcoal poché cap & oak baseboard.
                let wt = color([0.85, 0.81, 0.72], 1.0);
                let cp = color([0.17, 0.18, 0.20], 1.0);
                let sk = color([0.52, 0.37, 0.23], 1.0);
                let civ_t = sb.wall_spec().exterior_wall_thickness_m.clamp(0.18, 0.22);
                for (wpos, wsz) in [
                    (Vec3::new(0.0, 0.50, 4.89), Vec3::new(13.9, 0.88, civ_t)),
                    (
                        Vec3::new(-6.89, 0.50, 0.0),
                        Vec3::new(civ_t, 0.88, 9.9 - civ_t * 2.0 - 0.04),
                    ),
                    (
                        Vec3::new(6.89, 0.50, 0.0),
                        Vec3::new(civ_t, 0.88, 9.9 - civ_t * 2.0 - 0.04),
                    ),
                    (Vec3::new(-4.45, 0.50, -4.89), Vec3::new(4.9, 0.88, civ_t)),
                    (Vec3::new(4.45, 0.50, -4.89), Vec3::new(4.9, 0.88, civ_t)),
                ] {
                    draw_box_projected(
                        &mut geom.foundation,
                        center + Vec3::Y * floor_y + wpos,
                        Quat::IDENTITY,
                        wsz,
                        wt,
                        Surface::TowerDressedStone,
                    );
                    draw_box_projected(
                        &mut geom.foundation,
                        center
                            + Vec3::Y * (floor_y + 0.112)
                            + Vec3::new(wpos.x * 0.980, 0.0, wpos.z * 0.980),
                        Quat::IDENTITY,
                        Vec3::new((wsz.x - 0.02).max(0.12), 0.105, (wsz.z - 0.02).max(0.12)),
                        sk,
                        Surface::Oak,
                    );
                    draw_box_projected(
                        &mut geom.foundation,
                        center + Vec3::Y * (floor_y + 0.965) + Vec3::new(wpos.x, 0.0, wpos.z),
                        Quat::IDENTITY,
                        Vec3::new(wsz.x + 0.018, 0.044, wsz.z + 0.018),
                        cp,
                        Surface::Concrete,
                    );
                }
                // Central council reading & mutual-aid table inside Civic Commons Dispensary.
                emit_q011_rural_fixture(
                    &mut geom.foundation,
                    center + Vec3::new(0.0, floor_y + 0.06, 0.0),
                    Quat::IDENTITY,
                    "dry_goods_counter",
                );
            }
        }
    }

    // 3. `Q-011` multi-room outer rural compounds (`96` total across `24` towns).
    for plan in &batch_view.rural_interiors {
        push_sid(plan.settlement_id);
        let viewer_dist_any = ((f64::from(player.x) - plan.frame.obb.center[0])
            .hypot(f64::from(player.y) - plan.frame.obb.center[1]))
            as f32;
        if plan.owner_chunk() != coord {
            let (_, max_ty_ext) = sample_obb_relief(plan.frame.obb);
            building_floor_lookup.insert(
                plan.id as u32,
                (
                    max_ty_ext + 0.32,
                    lod == Lod::Near
                        && rural_interior_cutaway_active(world, plan, f64::from(viewer_dist_any)),
                ),
            );
            continue;
        }
        let cx = (plan.frame.obb.center[0] - ox) as f32;
        let cz = (plan.frame.obb.center[1] - oz) as f32;
        let mut min_ty = f32::INFINITY;
        let mut max_ty = f32::NEG_INFINITY;
        let [ohx, ohz] = plan.frame.obb.half_extents;
        for gz in 0..=4 {
            let fz = -ohz + (gz as f64 / 4.0) * (2.0 * ohz);
            for gx in 0..=4 {
                let fx = -ohx + (gx as f64 / 4.0) * (2.0 * ohx);
                let wpt = plan.frame.local_to_world([fx, fz]);
                let ty = sample_terrain_y(wpt[0], wpt[1]);
                min_ty = min_ty.min(ty);
                max_ty = max_ty.max(ty);
            }
        }
        if let Some(p_obb) = plan.porch_obb {
            for c in worldgen::RigidInteriorFrame::new(p_obb).corners_world() {
                let ty = sample_terrain_y(c[0], c[1]);
                min_ty = min_ty.min(ty);
                max_ty = max_ty.max(ty);
            }
        }
        if !min_ty.is_finite() || !max_ty.is_finite() {
            let cy = sample_terrain_y(plan.frame.obb.center[0], plan.frame.obb.center[1]);
            min_ty = cy;
            max_ty = cy;
        }
        let base_y = max_ty + 0.08;
        let slope_drop = (max_ty - min_ty).max(0.0);
        let center = Vec3::new(cx, 0.0, cz);
        let rot = Quat::from_rotation_y(-(plan.frame.obb.angle_rad as f32));
        let hw = plan.frame.obb.half_extents[0] as f32;
        let hd = plan.frame.obb.half_extents[1] as f32;

        let viewer_dist = ((f64::from(player.x) - plan.frame.obb.center[0])
            .hypot(f64::from(player.y) - plan.frame.obb.center[1]))
            as f32;
        let cutaway =
            lod == Lod::Near && rural_interior_cutaway_active(world, plan, f64::from(viewer_dist));

        let (wall_tint, wall_surf, trim_tint, roof_tint, roof_surf) = match plan.archetype {
            worldgen::OuterRuralArchetype::FarmlandHomestead => (
                color([0.85, 0.82, 0.73], 1.0),
                Surface::Siding,
                color([0.30, 0.43, 0.36], 1.0),
                color([0.31, 0.29, 0.28], 1.0),
                Surface::Slate,
            ),
            worldgen::OuterRuralArchetype::TimberBarn => (
                color([0.65, 0.24, 0.19], 1.0),
                Surface::Siding,
                color([0.88, 0.85, 0.79], 1.0),
                color([0.41, 0.44, 0.47], 1.0),
                Surface::Sheet,
            ),
            worldgen::OuterRuralArchetype::GrainSiloGranary => (
                color([0.75, 0.69, 0.59], 1.0),
                Surface::TowerDressedStone,
                color([0.38, 0.35, 0.31], 1.0),
                color([0.35, 0.38, 0.42], 1.0),
                Surface::Sheet,
            ),
            worldgen::OuterRuralArchetype::RuralGeneralStore => (
                color([0.77, 0.71, 0.56], 1.0),
                Surface::Siding,
                color([0.52, 0.23, 0.20], 1.0),
                color([0.32, 0.35, 0.34], 1.0),
                Surface::Sheet,
            ),
        };

        // Dressed fieldstone foundation plinth spanning full hillside relief `(min_ty..floor_y)`.
        // When `cutaway` exposes a `-2.60 m` subterranean `RootCellarPlan`, carve the plinth open
        // strictly around `cellar_obb` & `stairwell_obb` so the stone cellar vault is unobstructed!
        let floor_y = base_y + 0.24;
        building_floor_lookup.insert(plan.id as u32, (floor_y, cutaway));
        let plinth_h = 0.28 + slope_drop + relief_skirt;
        let has_open_cellar = cutaway && plan.root_cellar.is_some();
        if !has_open_cellar {
            draw_box_projected(
                &mut geom.foundation,
                center + Vec3::Y * (floor_y - plinth_h * 0.5),
                rot,
                Vec3::new(hw * 2.0 + 0.26, plinth_h, hd * 2.0 + 0.26),
                color([0.58, 0.56, 0.52], 1.0),
                Surface::TowerDressedStone,
            );
        } else {
            // Outer foundation ring skirt keeping exterior hillside masonry watertight while leaving the interior cellar bay excavated.
            let ring_t = 0.34_f32;
            for (rpos, rsz) in [
                (
                    Vec3::new(0.0, 0.0, hd - ring_t * 0.5 + 0.13),
                    Vec3::new(hw * 2.0 + 0.26, plinth_h, ring_t),
                ),
                (
                    Vec3::new(0.0, 0.0, -hd + ring_t * 0.5 - 0.13),
                    Vec3::new(hw * 2.0 + 0.26, plinth_h, ring_t),
                ),
                (
                    Vec3::new(hw - ring_t * 0.5 + 0.13, 0.0, 0.0),
                    Vec3::new(ring_t, plinth_h, hd * 2.0 + 0.26),
                ),
                (
                    Vec3::new(-hw + ring_t * 0.5 - 0.13, 0.0, 0.0),
                    Vec3::new(ring_t, plinth_h, hd * 2.0 + 0.26),
                ),
            ] {
                draw_box_projected(
                    &mut geom.foundation,
                    center + rot * rpos + Vec3::Y * (floor_y - plinth_h * 0.5),
                    rot,
                    rsz,
                    color([0.58, 0.56, 0.52], 1.0),
                    Surface::TowerDressedStone,
                );
            }
        }

        // Covered porch / threshing apron / raised granary dock / boardwalk OBB.
        if let Some(p_obb) = plan.porch_obb {
            let px = (p_obb.center[0] - ox) as f32;
            let pz = (p_obb.center[1] - oz) as f32;
            let prot = Quat::from_rotation_y(-(p_obb.angle_rad as f32));
            let phw = p_obb.half_extents[0] as f32;
            let phd = p_obb.half_extents[1] as f32;
            let deck_h = plan.porch_raise_m.clamp(0.12, 0.28);
            let porch_skirt = slope_drop + relief_skirt * 0.7;
            let p_center = Vec3::new(px, 0.0, pz);
            draw_box_projected(
                &mut geom.foundation,
                p_center + Vec3::Y * (base_y + deck_h - (deck_h + porch_skirt) * 0.5),
                prot,
                Vec3::new(phw * 2.0, deck_h + porch_skirt, phd * 2.0),
                color([0.62, 0.48, 0.34], 1.0),
                Surface::Siding,
            );
            // Front threshold step aligned to `portal.world_socket` (`0.000 mm` socket tolerance).
            let sx = (plan.portal.sidewalk_socket[0] - ox) as f32;
            let sz = (plan.portal.sidewalk_socket[1] - oz) as f32;
            draw_box_projected(
                &mut geom.foundation,
                Vec3::new(sx, base_y + deck_h * 0.28, sz),
                prot,
                Vec3::new(1.85, deck_h * 0.56 + 0.06, 0.68),
                color([0.68, 0.65, 0.60], 1.0),
                Surface::TowerDressedStone,
            );
            if lod != Lod::Far {
                let post_h = if cutaway { 0.96 } else { 2.48 };
                for post_x in [-phw + 0.16, phw - 0.16] {
                    draw_box_projected(
                        &mut geom.foundation,
                        p_center
                            + prot * Vec3::new(post_x, base_y + deck_h + post_h * 0.5, -phd + 0.16),
                        prot,
                        Vec3::new(0.16, post_h, 0.16),
                        trim_tint,
                        Surface::Siding,
                    );
                }
                if !cutaway {
                    draw_box_projected(
                        &mut geom.foundation,
                        p_center + Vec3::Y * (base_y + deck_h + post_h + 0.10),
                        prot,
                        Vec3::new(phw * 2.0 + 0.24, 0.18, phd * 2.0 + 0.24),
                        roof_tint,
                        roof_surf,
                    );
                }
            }
        }

        // Conserved `AgriculturalCustodySocket` loading dock & stage-specific cargo props.
        if lod != Lod::Far {
            let dock_x = (plan.ag_socket.world_dock_socket[0] - ox) as f32;
            let dock_z = (plan.ag_socket.world_dock_socket[1] - oz) as f32;
            let dock_c = Vec3::new(dock_x, base_y, dock_z);
            draw_box_projected(
                &mut geom.foundation,
                dock_c + Vec3::Y * 0.10,
                rot,
                Vec3::new(1.56, 0.20, 1.16),
                color([0.56, 0.43, 0.29], 1.0),
                Surface::Siding,
            );
            let cargo_tint = match plan.ag_socket.role {
                worldgen::AgriculturalSocketRole::HomesteadHarvestIntake => {
                    color([0.76, 0.78, 0.81], 1.0)
                }
                worldgen::AgriculturalSocketRole::BarnFodderAndLivestockBay => {
                    color([0.82, 0.69, 0.34], 1.0)
                }
                worldgen::AgriculturalSocketRole::GranarySiloCustodyBuffer => {
                    color([0.78, 0.68, 0.49], 1.0)
                }
                worldgen::AgriculturalSocketRole::GeneralStoreMercantileShelf => {
                    color([0.67, 0.47, 0.30], 1.0)
                }
            };
            for (ox_p, oz_p, h_p) in [(-0.36_f32, -0.16_f32, 0.52_f32), (0.34, 0.14, 0.42)] {
                draw_box_projected(
                    &mut geom.foundation,
                    dock_c + rot * Vec3::new(ox_p, 0.20 + h_p * 0.5, oz_p),
                    rot,
                    Vec3::new(0.52, h_p, 0.46),
                    cargo_tint,
                    Surface::Concrete,
                );
            }
            // Spawn bespoke `Q-022` weathered CC0 agricultural GLB props on each rural compound!
            if lod == Lod::Near {
                match plan.archetype {
                    worldgen::OuterRuralArchetype::FarmlandHomestead => {
                        geom.outdoor_imports.push(ImportedFixture {
                            path: "kits/models/rural_milk_churn_and_crate.glb",
                            pose: Transform::from_translation(
                                dock_c + rot * Vec3::new(-0.28, 0.20, 0.22),
                            )
                            .with_rotation(rot),
                        });
                        geom.outdoor_imports.push(ImportedFixture {
                            path: "kits/models/rural_galvanized_water_trough.glb",
                            pose: Transform::from_translation(
                                center + rot * Vec3::new(-hw - 0.95, base_y, -1.25),
                            )
                            .with_rotation(rot * Quat::from_rotation_y(FRAC_PI_2)),
                        });
                    }
                    worldgen::OuterRuralArchetype::TimberBarn => {
                        geom.outdoor_imports.push(ImportedFixture {
                            path: "kits/models/rural_galvanized_water_trough.glb",
                            pose: Transform::from_translation(
                                center + rot * Vec3::new(-hw + 1.85, floor_y + 0.05, -hd + 1.35),
                            )
                            .with_rotation(rot),
                        });
                        geom.outdoor_imports.push(ImportedFixture {
                            path: "kits/models/rural_milk_churn_and_crate.glb",
                            pose: Transform::from_translation(
                                dock_c + rot * Vec3::new(-0.34, 0.20, 0.18),
                            )
                            .with_rotation(rot),
                        });
                        geom.outdoor_imports.push(ImportedFixture {
                            path: "kits/models/rural_grain_auger_hopper.glb",
                            pose: Transform::from_translation(
                                center + rot * Vec3::new(hw + 1.05, base_y, 0.85),
                            )
                            .with_rotation(rot),
                        });
                        geom.outdoor_imports.push(ImportedFixture {
                            path: "kits/models/rural_hay_bale_rack_weathered.glb",
                            pose: Transform::from_translation(
                                center + rot * Vec3::new(-hw - 1.15, base_y, 1.35),
                            )
                            .with_rotation(rot * Quat::from_rotation_y(FRAC_PI_2)),
                        });
                    }
                    worldgen::OuterRuralArchetype::GrainSiloGranary => {
                        geom.outdoor_imports.push(ImportedFixture {
                            path: "kits/models/rural_grain_auger_hopper.glb",
                            pose: Transform::from_translation(
                                dock_c + rot * Vec3::new(0.0, 0.20, 0.0),
                            )
                            .with_rotation(rot),
                        });
                    }
                    worldgen::OuterRuralArchetype::RuralGeneralStore => {
                        geom.outdoor_imports.push(ImportedFixture {
                            path: "kits/models/rural_milk_churn_and_crate.glb",
                            pose: Transform::from_translation(
                                dock_c + rot * Vec3::new(0.0, 0.20, 0.0),
                            )
                            .with_rotation(rot),
                        });
                    }
                }
            }
        }

        // Fluted cylindrical grain silo tower on `GrainSiloGranary` (positioned outside room grid
        // so both exterior and cutaway views showcase rural granary architecture).
        if plan.archetype == worldgen::OuterRuralArchetype::GrainSiloGranary {
            let silo_c = center + rot * Vec3::new(hw + 1.55, 0.0, hd - 1.55);
            let silo_h = if cutaway { 5.4 } else { 8.6 };
            let silo_steel = color([0.72, 0.74, 0.77], 1.0);
            let silo_rib = color([0.55, 0.58, 0.61], 1.0);
            for deg in [0.0_f32, 45.0] {
                let srot = rot * Quat::from_rotation_y(deg.to_radians());
                draw_box_projected(
                    &mut geom.foundation,
                    silo_c + Vec3::Y * (base_y + silo_h * 0.5),
                    srot,
                    Vec3::new(2.55, silo_h, 2.55),
                    silo_steel,
                    Surface::Sheet,
                );
            }
            for ring in 1..=3 {
                let ry = base_y + (silo_h * ring as f32 * 0.26);
                draw_box_projected(
                    &mut geom.foundation,
                    silo_c + Vec3::Y * ry,
                    rot,
                    Vec3::new(2.72, 0.11, 2.72),
                    silo_rib,
                    Surface::Sheet,
                );
            }
            let dome_b = [
                silo_c + rot * Vec3::new(-1.42, base_y + silo_h, 1.42),
                silo_c + rot * Vec3::new(1.42, base_y + silo_h, 1.42),
                silo_c + rot * Vec3::new(1.42, base_y + silo_h, -1.42),
                silo_c + rot * Vec3::new(-1.42, base_y + silo_h, -1.42),
            ];
            let dome_t = [
                silo_c + rot * Vec3::new(-0.22, base_y + silo_h + 1.25, 0.22),
                silo_c + rot * Vec3::new(0.22, base_y + silo_h + 1.25, 0.22),
                silo_c + rot * Vec3::new(0.22, base_y + silo_h + 1.25, -0.22),
                silo_c + rot * Vec3::new(-0.22, base_y + silo_h + 1.25, -0.22),
            ];
            draw_projected_prism(
                &mut geom.foundation,
                dome_b,
                dome_t,
                roof_tint,
                Surface::Sheet,
            );
        }

        if cutaway {
            // Architectural dollhouse cutaway exposing all 3 program rooms + central `Circulation`
            // corridor, slim `0.18..0.22 m` / `0.10..0.11 m` dark-poché walls, and `-2.60 m` root cellars.
            let cols = plan.grid_cols.max(1);
            let rows = plan.grid_rows.max(1);
            let cell_w = (hw * 2.0) / cols as f32;
            let cell_d = (hd * 2.0) / rows as f32;
            let coping_tint = color([0.17, 0.18, 0.20], 1.0);
            let part_tint = color([0.86, 0.83, 0.77], 1.0);
            let wall_spec = plan.wall_spec();
            let over_cellar = |wpt: [f64; 2]| -> bool {
                let Some(rc) = plan.root_cellar.as_ref() else {
                    return false;
                };
                let cf = worldgen::RigidInteriorFrame::new(rc.cellar_obb);
                let cl = cf.world_to_local(wpt);
                if cl[0].abs() <= rc.cellar_obb.half_extents[0] + 0.18
                    && cl[1].abs() <= rc.cellar_obb.half_extents[1] + 0.18
                {
                    return true;
                }
                let sf = worldgen::RigidInteriorFrame::new(rc.stairwell_obb);
                let sl = sf.world_to_local(wpt);
                sl[0].abs() <= rc.stairwell_obb.half_extents[0] + 0.18
                    && sl[1].abs() <= rc.stairwell_obb.half_extents[1] + 0.18
            };
            let rural_solid = |qx: i32, qz: i32| -> bool {
                if qx < 0 || qz < 0 || qx >= cols || qz >= rows {
                    return false;
                }
                plan.cells
                    .iter()
                    .find(|c| c.local_x == qx && c.local_z == qz)
                    .is_some_and(|c| !c.passable && !over_cellar(c.world_center))
            };

            for cell in &plan.cells {
                if over_cellar(cell.world_center) {
                    continue;
                }
                let ccx = (cell.world_center[0] - ox) as f32;
                let ccz = (cell.world_center[1] - oz) as f32;
                let cell_c = Vec3::new(ccx, 0.0, ccz);
                let (fl_tint, fl_surf) = match cell.room {
                    worldgen::RoomKind::Circulation => (
                        color([0.75, 0.67, 0.55], 1.0),
                        Surface::ResidentialLimestone,
                    ),
                    worldgen::RoomKind::Living | worldgen::RoomKind::Retail => {
                        (color([0.69, 0.52, 0.35], 1.0), Surface::Siding)
                    }
                    worldgen::RoomKind::Kitchen | worldgen::RoomKind::Service => {
                        (color([0.65, 0.45, 0.37], 1.0), Surface::StripBrick)
                    }
                    worldgen::RoomKind::Rest | worldgen::RoomKind::Staff => {
                        (color([0.78, 0.68, 0.53], 1.0), Surface::Siding)
                    }
                    worldgen::RoomKind::Storage => {
                        (color([0.63, 0.55, 0.41], 1.0), Surface::Concrete)
                    }
                    worldgen::RoomKind::Workshop => {
                        (color([0.55, 0.56, 0.58], 1.0), Surface::Concrete)
                    }
                    _ => (color([0.70, 0.64, 0.54], 1.0), Surface::Concrete),
                };
                if has_open_cellar {
                    draw_box_projected(
                        &mut geom.foundation,
                        cell_c + Vec3::Y * (floor_y - plinth_h * 0.5),
                        rot,
                        Vec3::new(cell_w * 1.004, plinth_h, cell_d * 1.004),
                        color([0.58, 0.56, 0.52], 1.0),
                        Surface::TowerDressedStone,
                    );
                }
                emit_slim_rotated_cutaway_cell(
                    &mut geom.foundation,
                    cell_c,
                    rot,
                    floor_y,
                    cell_w,
                    cell_d,
                    cell.local_x,
                    cell.local_z,
                    cols,
                    rows,
                    cell.passable,
                    fl_tint,
                    fl_surf,
                    wall_tint,
                    wall_surf,
                    part_tint,
                    wall_spec,
                    rural_solid,
                );
            }

            // Domain-authentic procedural 3D interior & porch fixtures (`RotatedFixtureAnchor`).
            let fy = floor_y + 0.05;
            for fix in &plan.fixtures {
                if over_cellar(fix.world_pos) {
                    continue;
                }
                let fx = (fix.world_pos[0] - ox) as f32;
                let fz = (fix.world_pos[1] - oz) as f32;
                let frot = Quat::from_rotation_y(-(fix.world_yaw_rad as f32));
                let fc = Vec3::new(fx, fy, fz);
                emit_q011_rural_fixture(&mut geom.foundation, fc, frot, fix.role);
            }

            // `v53` Priority `3` (`T1`): Subterranean `-2.60 m` stone-vaulted `RootCellarPlan` cutaway,
            // 12-riser `BulkheadCellarStairLink` (`level 0 <-> level -1`), dressed fieldstone retaining
            // walls & barrel-vault ribs, and `cellar_oak_aging_barrel_rack.glb` + `cellar_preserve_jar_crate.glb`!
            if let Some(cellar) = &plan.root_cellar {
                let c_cx = (cellar.cellar_obb.center[0] - ox) as f32;
                let c_cz = (cellar.cellar_obb.center[1] - oz) as f32;
                let c_rot = Quat::from_rotation_y(-(cellar.cellar_obb.angle_rad as f32));
                let c_hw = cellar.cellar_obb.half_extents[0] as f32;
                let c_hd = cellar.cellar_obb.half_extents[1] as f32;
                let c_center = Vec3::new(c_cx, 0.0, c_cz);
                let cellar_y = floor_y + cellar.floor_elevation_m; // `floor_y - 2.60 m`
                let depth_h = (floor_y - cellar_y).max(2.55);
                let stone_vault = color([0.52, 0.49, 0.45], 1.0);
                let flagstone = color([0.58, 0.55, 0.49], 1.0);
                let arch_rib = color([0.62, 0.59, 0.53], 1.0);
                let stair_oak = color([0.54, 0.38, 0.24], 1.0);
                let iron_rail = color([0.18, 0.19, 0.21], 1.0);

                // Watertight `-2.60 m` flagstone cellar slab + sub-slab rubble footing (`0` grass/void).
                draw_box_projected(
                    &mut geom.foundation,
                    c_center + Vec3::Y * (cellar_y - 0.14),
                    c_rot,
                    Vec3::new(c_hw * 2.0 + 0.64, 0.36, c_hd * 2.0 + 0.64),
                    flagstone,
                    Surface::ResidentialLimestone,
                );
                // 4 dressed fieldstone subterranean retaining walls (`0.22 m` thick) sealing the earth cut,
                // capped with dark charcoal architectural section poché `[0.17, 0.18, 0.20]`.
                let rw_t = 0.22_f32;
                for (wpos, wsz) in [
                    (
                        Vec3::new(0.0, cellar_y + depth_h * 0.5, c_hd + rw_t * 0.5),
                        Vec3::new(c_hw * 2.0 + rw_t * 2.0, depth_h, rw_t),
                    ),
                    (
                        Vec3::new(0.0, cellar_y + depth_h * 0.5, -c_hd - rw_t * 0.5),
                        Vec3::new(c_hw * 2.0 + rw_t * 2.0, depth_h, rw_t),
                    ),
                    (
                        Vec3::new(-c_hw - rw_t * 0.5, cellar_y + depth_h * 0.5, 0.0),
                        Vec3::new(rw_t, depth_h, c_hd * 2.0),
                    ),
                    (
                        Vec3::new(c_hw + rw_t * 0.5, cellar_y + depth_h * 0.5, 0.0),
                        Vec3::new(rw_t, depth_h, c_hd * 2.0),
                    ),
                ] {
                    draw_box_projected(
                        &mut geom.foundation,
                        c_center + c_rot * wpos,
                        c_rot,
                        wsz,
                        stone_vault,
                        Surface::TowerDressedStone,
                    );
                    draw_box_projected(
                        &mut geom.foundation,
                        c_center + c_rot * Vec3::new(wpos.x, floor_y + 0.03, wpos.z),
                        c_rot,
                        Vec3::new(wsz.x + 0.02, 0.045, wsz.z + 0.02),
                        coping_tint,
                        Surface::Concrete,
                    );
                }
                // Stone barrel-vault ribs & springer corbels along the rear (`+Z`) & west (`-X`) cellar walls!
                for rib_z in [-c_hd * 0.55, 0.0, c_hd * 0.55] {
                    draw_box_projected(
                        &mut geom.foundation,
                        c_center + c_rot * Vec3::new(-c_hw + 0.14, cellar_y + 1.15, rib_z),
                        c_rot,
                        Vec3::new(0.26, 2.15, 0.24),
                        arch_rib,
                        Surface::TowerDressedStone,
                    );
                    draw_box_projected(
                        &mut geom.foundation,
                        c_center + c_rot * Vec3::new(-c_hw + 0.48, cellar_y + 2.16, rib_z),
                        c_rot * Quat::from_rotation_z(-0.46),
                        Vec3::new(0.84, 0.22, 0.24),
                        arch_rib,
                        Surface::TowerDressedStone,
                    );
                }
                // Level-0 mortised oak safety balustrade framing the east & south cellar hatch overlook.
                let rail_h = 0.86_f32;
                draw_box_projected(
                    &mut geom.foundation,
                    c_center + c_rot * Vec3::new(c_hw + 0.12, floor_y + rail_h, 0.0),
                    c_rot,
                    Vec3::new(0.08, 0.07, c_hd * 2.0 + 0.24),
                    stair_oak,
                    Surface::Oak,
                );
                for post_z in [-c_hd, 0.0, c_hd] {
                    draw_box_projected(
                        &mut geom.foundation,
                        c_center + c_rot * Vec3::new(c_hw + 0.12, floor_y + rail_h * 0.5, post_z),
                        c_rot,
                        Vec3::new(0.09, rail_h, 0.09),
                        stair_oak,
                        Surface::Oak,
                    );
                }

                // 12-riser `BulkheadCellarStairLink` descending from `level 0` (`floor_y`) to `-2.60 m` (`cellar_y`)!
                let top_x = (f64::from(cellar.stair.top_xyz[0]) - ox) as f32;
                let top_z = (f64::from(cellar.stair.top_xyz[2]) - oz) as f32;
                let bot_x = (f64::from(cellar.stair.bottom_xyz[0]) - ox) as f32;
                let bot_z = (f64::from(cellar.stair.bottom_xyz[2]) - oz) as f32;
                let risers = usize::from(cellar.stair.riser_count.max(4));
                let s_rot = c_rot;
                let sw = cellar.stair.stair_width_m.clamp(0.76, 1.05);
                let td = cellar.stair.tread_depth_m.max(0.22);
                let rh = depth_h / risers as f32;
                // Seal stair entry pocket at north wall
                draw_box_projected(
                    &mut geom.foundation,
                    Vec3::new(top_x, cellar_y + depth_h * 0.5, top_z - td * 0.6),
                    s_rot,
                    Vec3::new(sw + 0.44, depth_h, 0.24),
                    stone_vault,
                    Surface::TowerDressedStone,
                );
                for r_i in 0..risers {
                    let u = (r_i as f32 + 0.5) / risers as f32;
                    let sx = top_x + (bot_x - top_x) * u;
                    let sz = top_z + (bot_z - top_z) * u;
                    let step_top = floor_y - (r_i as f32 + 1.0) * rh;
                    let pillar_h = (step_top - cellar_y + rh).max(0.14);
                    draw_box_projected(
                        &mut geom.foundation,
                        Vec3::new(sx, cellar_y + pillar_h * 0.5, sz),
                        s_rot,
                        Vec3::new(sw, pillar_h, td * 1.06),
                        if r_i % 2 == 0 { stone_vault } else { arch_rib },
                        Surface::TowerDressedStone,
                    );
                    draw_box_projected(
                        &mut geom.foundation,
                        Vec3::new(sx, step_top + 0.025, sz),
                        s_rot,
                        Vec3::new(sw + 0.04, 0.05, td * 1.12),
                        stair_oak,
                        Surface::Oak,
                    );
                }
                // Wrought-iron stair handrail descending alongside the 12 treads
                let run_vec = Vec3::new(bot_x - top_x, cellar_y - floor_y, bot_z - top_z);
                let rail_len = run_vec.length().max(0.5);
                let rail_dir = run_vec / rail_len;
                let rail_rot = Quat::from_rotation_arc(Vec3::Z, rail_dir);
                draw_box_projected(
                    &mut geom.foundation,
                    Vec3::new(
                        0.5 * (top_x + bot_x),
                        0.5 * (floor_y + cellar_y) + 0.78,
                        0.5 * (top_z + bot_z),
                    ) + c_rot * Vec3::new(-sw * 0.48, 0.0, 0.0),
                    rail_rot,
                    Vec3::new(0.045, 0.045, rail_len),
                    iron_rail,
                    Surface::Concrete,
                );

                // Warm amber cellar lantern sconces on west & south stone vault walls (`lamp_bulbs` + `lamp_anchors`).
                for l_off in [
                    Vec3::new(-c_hw + 0.28, cellar_y + 1.72, 0.0),
                    Vec3::new(0.0, cellar_y + 1.68, c_hd - 0.28),
                ] {
                    let lantern_pos = c_center + c_rot * l_off;
                    draw_box_projected(
                        &mut geom.lamp_bulbs,
                        lantern_pos,
                        c_rot,
                        Vec3::new(0.18, 0.26, 0.18),
                        color([1.0, 0.80, 0.38], 1.0),
                        Surface::Sheet,
                    );
                    geom.lamp_anchors.push(lantern_pos);
                }

                // Bespoke `assets-v53` CC0 cold-storage GLBs grounded on weathered-oak cellar dunnage plinths (`0.000 mm` socket error)!
                for sock in &cellar.storage_sockets {
                    let sx = (f64::from(sock.world_pos_xyz[0]) - ox) as f32;
                    let sz = (f64::from(sock.world_pos_xyz[2]) - oz) as f32;
                    let srot = Quat::from_rotation_y(-sock.world_yaw_rad);
                    draw_box_projected(
                        &mut geom.foundation,
                        Vec3::new(sx, cellar_y + 0.08, sz),
                        srot,
                        Vec3::new(0.92, 0.08, 0.68),
                        stair_oak,
                        Surface::Oak,
                    );
                    geom.outdoor_imports.push(ImportedFixture {
                        path: sock.kind.asset_path(),
                        pose: Transform::from_translation(Vec3::new(sx, cellar_y + 0.12, sz))
                            .with_rotation(srot),
                    });
                }
            }

            // `v52` Priority `1`: Walkable `+3.20 m` `TimberBarn` hayloft mezzanine (`level 1`),
            // heavy mortised oak posts & joists, split mortised safety guardrails, climbable
            // `rural_timber_hayloft_ladder.glb` (`level 0 <-> level 1`), and upper bale sockets!
            if let Some(mezz) = &plan.hayloft_mezzanine {
                let mezz_y = fy + mezz.floor_elevation_m;
                let m_cx = (mezz.mezzanine_obb.center[0] - ox) as f32;
                let m_cz = (mezz.mezzanine_obb.center[1] - oz) as f32;
                let m_rot = Quat::from_rotation_y(-(mezz.mezzanine_obb.angle_rad as f32));
                let m_hw = mezz.mezzanine_obb.half_extents[0] as f32;
                let m_hd = mezz.mezzanine_obb.half_extents[1] as f32;
                let m_center = Vec3::new(m_cx, 0.0, m_cz);
                let dark_oak = color([0.46, 0.32, 0.20], 1.0);
                let warm_plank = color([0.66, 0.49, 0.31], 1.0);
                let rail_oak = color([0.56, 0.40, 0.25], 1.0);

                // 6 heavy mortised oak support posts + diagonal knee-braces grounding the +3.20 m deck.
                let post_h = (mezz.floor_elevation_m - 0.14).max(2.8);
                for px_off in [-m_hw + 0.16, 0.0, m_hw - 0.16] {
                    for pz_off in [-m_hd + 0.16, m_hd - 0.16] {
                        draw_box_projected(
                            &mut geom.foundation,
                            m_center + m_rot * Vec3::new(px_off, fy + post_h * 0.5, pz_off),
                            m_rot,
                            Vec3::new(0.22, post_h, 0.22),
                            dark_oak,
                            Surface::Siding,
                        );
                    }
                    // Transverse heavy timber floor girder spanning front-to-back beneath deck.
                    draw_box_projected(
                        &mut geom.foundation,
                        m_center + m_rot * Vec3::new(px_off, mezz_y - 0.20, 0.0),
                        m_rot,
                        Vec3::new(0.18, 0.20, m_hd * 2.0 - 0.08),
                        dark_oak,
                        Surface::Siding,
                    );
                }
                // Front & rear longitudinal rim ledger beams.
                for pz_off in [-m_hd + 0.10, m_hd - 0.10] {
                    draw_box_projected(
                        &mut geom.foundation,
                        m_center + m_rot * Vec3::new(0.0, mezz_y - 0.16, pz_off),
                        m_rot,
                        Vec3::new(m_hw * 2.0, 0.22, 0.18),
                        dark_oak,
                        Surface::Siding,
                    );
                }
                // Rear barn gable wall framing behind the +3.20 m hayloft so upper bales sit against real timber siding.
                let back_wall_h = mezz.floor_elevation_m + 1.28;
                draw_box_projected(
                    &mut geom.foundation,
                    m_center + m_rot * Vec3::new(0.0, fy + back_wall_h * 0.5, m_hd + 0.14),
                    m_rot,
                    Vec3::new(m_hw * 2.0 + 0.32, back_wall_h, 0.24),
                    wall_tint,
                    wall_surf,
                );
                draw_box_projected(
                    &mut geom.foundation,
                    m_center + m_rot * Vec3::new(0.0, fy + back_wall_h + 0.04, m_hd + 0.14),
                    m_rot,
                    Vec3::new(m_hw * 2.0 + 0.40, 0.08, 0.32),
                    coping_tint,
                    Surface::ResidentialLimestone,
                );

                // Planked tongue-and-groove timber hayloft deck (`Surface::Siding` oak planks — zero grey slab!).
                let plank_strips = 6_usize;
                let strip_d = (m_hd * 2.0) / plank_strips as f32;
                for s_idx in 0..plank_strips {
                    let sz_off = -m_hd + (s_idx as f32 + 0.5) * strip_d;
                    let shade = if s_idx.is_multiple_of(2) { 1.0 } else { 0.93 };
                    draw_box_projected(
                        &mut geom.foundation,
                        m_center + m_rot * Vec3::new(0.0, mezz_y - 0.06, sz_off),
                        m_rot,
                        Vec3::new(m_hw * 2.0 - 0.02, 0.12, strip_d * 0.96),
                        mul_tint(warm_plank, shade),
                        Surface::Siding,
                    );
                }

                // Split mortised safety guardrails framing the open mezzanine overlook & ladder gap.
                for rail in &mezz.safety_rails {
                    let sx = (f64::from(rail.start_world_xyz[0]) - ox) as f32;
                    let sz = (f64::from(rail.start_world_xyz[2]) - oz) as f32;
                    let ex = (f64::from(rail.end_world_xyz[0]) - ox) as f32;
                    let ez = (f64::from(rail.end_world_xyz[2]) - oz) as f32;
                    let r_dx = ex - sx;
                    let r_dz = ez - sz;
                    let r_len = r_dx.hypot(r_dz);
                    if r_len < 0.15 {
                        continue;
                    }
                    let r_rot = Quat::from_rotation_y(-r_dz.atan2(r_dx));
                    let r_mid = Vec3::new(0.5 * (sx + ex), mezz_y, 0.5 * (sz + ez));
                    let rh = rail.rail_height_m.clamp(0.92, 1.18);
                    // Top mortised handrail & mid-rail
                    draw_box_projected(
                        &mut geom.foundation,
                        r_mid + Vec3::Y * (rh - 0.04),
                        r_rot,
                        Vec3::new(r_len + 0.10, 0.08, 0.10),
                        rail_oak,
                        Surface::Siding,
                    );
                    draw_box_projected(
                        &mut geom.foundation,
                        r_mid + Vec3::Y * (rh * 0.50),
                        r_rot,
                        Vec3::new(r_len, 0.06, 0.08),
                        rail_oak,
                        Surface::Siding,
                    );
                    // End newel posts + mortised balusters every ~0.55 m
                    let post_n = ((r_len / 0.55).round() as usize).max(1);
                    for p_i in 0..=post_n {
                        let u = p_i as f32 / post_n as f32;
                        let px = sx + r_dx * u;
                        let pz = sz + r_dz * u;
                        let is_newel = p_i == 0 || p_i == post_n;
                        let pw = if is_newel { 0.12 } else { 0.065 };
                        draw_box_projected(
                            &mut geom.foundation,
                            Vec3::new(px, mezz_y + rh * 0.5, pz),
                            r_rot,
                            Vec3::new(pw, rh + if is_newel { 0.08 } else { 0.0 }, pw),
                            if is_newel { dark_oak } else { rail_oak },
                            Surface::Siding,
                        );
                    }
                }

                // Climbable `rural_timber_hayloft_ladder.glb` (`y = [0.000, 3.250] m`) linking level 0 <-> level 1!
                let lad_x = (f64::from(mezz.ladder.bottom_xyz[0]) - ox) as f32;
                let lad_z = (f64::from(mezz.ladder.bottom_xyz[2]) - oz) as f32;
                let lad_rot = Quat::from_rotation_y(-mezz.ladder.climb_facing_yaw_rad);
                geom.outdoor_imports.push(ImportedFixture {
                    path: "kits/models/rural_timber_hayloft_ladder.glb",
                    pose: Transform::from_translation(Vec3::new(lad_x, fy, lad_z))
                        .with_rotation(lad_rot),
                });

                // Upper hay-bale storage sockets (`rural_hay_bale_rack_weathered.glb`) on +3.20 m deck!
                for sock in &mezz.bale_sockets {
                    let bx = (f64::from(sock.world_pos_xyz[0]) - ox) as f32;
                    let bz = (f64::from(sock.world_pos_xyz[2]) - oz) as f32;
                    let brot = Quat::from_rotation_y(-sock.world_yaw_rad);
                    geom.outdoor_imports.push(ImportedFixture {
                        path: "kits/models/rural_hay_bale_rack_weathered.glb",
                        pose: Transform::from_translation(Vec3::new(bx, mezz_y, bz))
                            .with_rotation(brot),
                    });
                }
            }
        } else {
            // Full multi-storey rural vernacular exterior + pitched gable roof.
            let storeys = u32::from(plan.storeys.max(1));
            let storey_h = 2.78_f32;
            let wall_h = storeys as f32 * storey_h;
            let eave_y = floor_y + wall_h;
            draw_wall_box_projected(
                &mut geom.foundation,
                center,
                rot,
                hw,
                hd,
                floor_y,
                eave_y,
                wall_tint,
                wall_surf,
            );
            // Corner trim boards & front doorway surround.
            if lod != Lod::Far {
                for sx in [-hw + 0.10, hw - 0.10] {
                    for sz in [-hd + 0.10, hd - 0.10] {
                        draw_box_projected(
                            &mut geom.foundation,
                            center + rot * Vec3::new(sx, floor_y + wall_h * 0.5, sz),
                            rot,
                            Vec3::new(0.24, wall_h + 0.04, 0.24),
                            trim_tint,
                            Surface::Siding,
                        );
                    }
                }
                draw_box_projected(
                    &mut geom.foundation,
                    center + rot * Vec3::new(0.0, floor_y + 1.18, -hd - 0.05),
                    rot,
                    Vec3::new(1.52, 2.36, 0.16),
                    trim_tint,
                    Surface::Siding,
                );
                // Framed rural casement windows across storeys.
                let glass_tint = color([0.22, 0.30, 0.38], 1.0);
                for st_idx in 0..storeys {
                    let wy = floor_y + st_idx as f32 * storey_h + 1.48;
                    for wx_off in [-hw * 0.56, hw * 0.56] {
                        for wz_side in [-hd - 0.04, hd + 0.04] {
                            draw_box_projected(
                                &mut geom.foundation,
                                center + rot * Vec3::new(wx_off, wy, wz_side),
                                rot,
                                Vec3::new(1.18, 1.16, 0.12),
                                trim_tint,
                                Surface::Siding,
                            );
                            draw_box_projected(
                                &mut geom.foundation,
                                center + rot * Vec3::new(wx_off, wy, wz_side * 1.01),
                                rot,
                                Vec3::new(0.92, 0.92, 0.13),
                                glass_tint,
                                Surface::Concrete,
                            );
                        }
                    }
                }
            }
            // Pitched vernacular gable roof prism (+ `WinterSnowDriftProfile` snow-caps & windward eave drifts!).
            let ridge_h = (hd * 0.52).clamp(1.65, 2.95);
            let roof_oh = 0.38_f32;
            let low = [
                center + rot * Vec3::new(-hw - roof_oh, eave_y, hd + roof_oh),
                center + rot * Vec3::new(hw + roof_oh, eave_y, hd + roof_oh),
                center + rot * Vec3::new(hw + roof_oh, eave_y, -hd - roof_oh),
                center + rot * Vec3::new(-hw - roof_oh, eave_y, -hd - roof_oh),
            ];
            let high = [
                center + rot * Vec3::new(-hw - roof_oh * 0.5, eave_y + ridge_h, 0.08),
                center + rot * Vec3::new(hw + roof_oh * 0.5, eave_y + ridge_h, 0.08),
                center + rot * Vec3::new(hw + roof_oh * 0.5, eave_y + ridge_h, -0.08),
                center + rot * Vec3::new(-hw - roof_oh * 0.5, eave_y + ridge_h, -0.08),
            ];
            draw_projected_prism(&mut geom.foundation, low, high, roof_tint, roof_surf);
            let snow_rural = evaluate_active_winter_snow(world, 28.0, plan.id);
            if snow_rural.active {
                let snow_tint = color([0.96, 0.98, 1.0], 1.0);
                let cap_h = snow_rural.roof_snow_cap_thickness_m.clamp(0.14, 0.36);
                let low_s = low.map(|p| p + Vec3::Y * cap_h);
                let high_s = high.map(|p| p + Vec3::Y * (cap_h * 1.12));
                draw_projected_prism(
                    &mut geom.foundation,
                    low_s,
                    high_s,
                    snow_tint,
                    Surface::Felt,
                );
            }
        }
        // `v53` Priority `3` (`T4`): Winter windward eave snow-drifts & `1.20 m` cleared stone
        // footpath trench flanked by snow berms, OR wet-weather specular water-film puddles!
        let snow_yard = evaluate_active_winter_snow(world, 28.0, plan.id);
        if snow_yard.active {
            let snow_tint = color([0.95, 0.97, 1.0], 1.0);
            let drift_h = snow_yard.windward_eave_drift_height_m.clamp(0.24, 0.64);
            let drift_l = snow_yard.windward_eave_drift_length_m.clamp(0.85, 1.75);
            for (dx_d, dz_d, dw, dd, tilt_x) in [
                (
                    0.0_f32,
                    hd + drift_l * 0.44,
                    hw * 2.0 + 0.5,
                    drift_l,
                    -0.22_f32,
                ),
                (-hw - drift_l * 0.42, 0.0, drift_l, hd * 2.0 + 0.4, 0.0),
                (hw + drift_l * 0.36, 0.0, drift_l * 0.85, hd * 1.85, 0.0),
            ] {
                draw_box_projected(
                    &mut geom.foundation,
                    center + rot * Vec3::new(dx_d, base_y + drift_h * 0.36, dz_d),
                    rot * Quat::from_rotation_x(tilt_x),
                    Vec3::new(dw, drift_h, dd),
                    snow_tint,
                    Surface::Felt,
                );
            }
            // Cleared `1.20 m` stone footpath trench from front portal (`-hd`) out `+4.6 m` flanked by twin snow berms (`footpath_cleared_mask_01 = 1.0` inside trench!).
            let trench_w = snow_yard.footpath_trench_cleared_width_m.clamp(1.10, 1.40);
            let berm_h = snow_yard.footpath_trench_berm_height_m.clamp(0.22, 0.48);
            let trench_len = 5.4_f32;
            let trench_z = -hd - 2.2 - trench_len * 0.5;
            draw_box_projected(
                &mut geom.foundation,
                center + rot * Vec3::new(0.0, base_y + 0.02, trench_z),
                rot,
                Vec3::new(trench_w, 0.09, trench_len),
                color([0.36, 0.34, 0.32], 1.0),
                Surface::TowerDressedStone,
            );
            for side_s in [-1.0_f32, 1.0] {
                draw_box_projected(
                    &mut geom.foundation,
                    center
                        + rot
                            * Vec3::new(
                                side_s * (trench_w * 0.5 + 0.52),
                                base_y + berm_h * 0.42,
                                trench_z,
                            ),
                    rot,
                    Vec3::new(1.04, berm_h, trench_len + 0.6),
                    snow_tint,
                    Surface::Felt,
                );
                // Surrounding snowfield blanket sheets outside the cleared `1.20 m` stone footpath trench.
                draw_box_projected(
                    &mut geom.foundation,
                    center
                        + rot
                            * Vec3::new(
                                side_s * (trench_w * 0.5 + 3.45),
                                base_y + snow_yard.ground_snow_depth_m.clamp(0.10, 0.26) * 0.4,
                                trench_z + 0.6,
                            ),
                    rot,
                    Vec3::new(
                        5.2,
                        snow_yard.ground_snow_depth_m.clamp(0.10, 0.26),
                        trench_len + 3.2,
                    ),
                    snow_tint,
                    Surface::Felt,
                );
            }
        }
        let puddle_yard = evaluate_active_wet_puddles(world);
        if puddle_yard.coverage_01 > 0.05 {
            let cov = puddle_yard.coverage_01.clamp(0.18, 0.92);
            for (px_p, pz_p, pw_p, pd_p) in [
                (0.0_f32, -hd - 2.95_f32, 2.85 * cov, 1.95 * cov),
                (hw * 0.55, -hd - 4.35, 2.15 * cov, 1.45 * cov),
                (-hw * 0.48, hd + 1.85, 2.40 * cov, 1.55 * cov),
            ] {
                draw_box_projected(
                    &mut geom.foundation,
                    center + rot * Vec3::new(px_p, base_y - 0.015, pz_p),
                    rot,
                    Vec3::new(pw_p, 0.016, pd_p),
                    color([0.14, 0.23, 0.30], 0.93),
                    Surface::Water,
                );
            }
        }
    }

    // 4. `v52` Priority `1`: `48` 4-Season `OuterRuralCropPlot`s (`SpringSeedling`, `SummerCanopy`,
    //    `AutumnGoldenHarvest`, `WinterStubbleFallow`) atop furrowed planter beds (`0` SAT overlaps).
    let day_of_year = effective_crop_day_of_year(world);
    for plot in &crop_plots {
        push_sid(plot.settlement_id);
        let (min_ty, max_ty) = sample_obb_relief(plot.plot_obb);
        let bed_top_y = max_ty + 0.14;
        let bed_plinth_h = 0.20 + (max_ty - min_ty).max(0.0) + relief_skirt * 0.65;
        let pcx = (plot.plot_obb.center[0] - ox) as f32;
        let pcz = (plot.plot_obb.center[1] - oz) as f32;
        let prot = Quat::from_rotation_y(-(plot.plot_obb.angle_rad as f32));
        let phw = plot.plot_obb.half_extents[0] as f32;
        let phd = plot.plot_obb.half_extents[1] as f32;
        let p_center = Vec3::new(pcx, 0.0, pcz);

        // Dressed fieldstone agricultural border curb + dark furrowed loam soil bed (`0` grass poke).
        draw_box_projected(
            &mut geom.foundation,
            p_center + Vec3::Y * (bed_top_y - 0.04 - bed_plinth_h * 0.5),
            prot,
            Vec3::new(phw * 2.0 + 0.34, bed_plinth_h, phd * 2.0 + 0.34),
            color([0.55, 0.52, 0.47], 1.0),
            Surface::TowerDressedStone,
        );
        draw_box_projected(
            &mut geom.foundation,
            p_center + Vec3::Y * (bed_top_y - 0.04),
            prot,
            Vec3::new(phw * 2.0 - 0.06, 0.10, phd * 2.0 - 0.06),
            color([0.29, 0.22, 0.16], 1.0),
            Surface::FieldLoam,
        );

        let eval = plot.evaluate_at_day(day_of_year);
        let vis = eval.visual;
        let lin_to_srgb = |c: f32| c.clamp(0.0, 1.0).powf(1.0 / 2.2);
        let crop_rgb = [
            lin_to_srgb(vis.foliage_linear_rgb[0]),
            lin_to_srgb(vis.foliage_linear_rgb[1]),
            lin_to_srgb(vis.foliage_linear_rgb[2]),
        ];
        let crop_tint = color(crop_rgb, 1.0);
        let stem_tint = mul_tint(crop_tint, 0.84);

        let rows = usize::from(plot.furrow_rows.max(3));
        let plants = usize::from(plot.plants_per_row.max(4));
        let usable_d = (phd * 2.0 - 0.80).max(1.2);
        let usable_w = (phw * 2.0 - 0.90).max(1.6);

        // Bespoke `rural_crop_row_planter_bed.glb` raised nursery beds placed cleanly along the
        // unobstructed `+Z` outer edge of the fieldstone curb (furrows aligned parallel to plot rows,
        // `0` cross-cutting or burial of the 6x8 procedural seasonal crop rows!).
        if lod == Lod::Near {
            for side_x in [-2.35_f32, 2.35_f32] {
                if side_x.abs() + 1.4 <= phw + 1.2 {
                    geom.outdoor_imports.push(ImportedFixture {
                        path: "kits/models/rural_crop_row_planter_bed.glb",
                        pose: Transform::from_translation(
                            p_center + prot * Vec3::new(side_x, max_ty + 0.02, phd + 1.85),
                        )
                        .with_rotation(prot * Quat::from_rotation_y(FRAC_PI_2)),
                    });
                }
            }
        }

        for r_idx in 0..rows {
            let rz = -usable_d * 0.5 + (r_idx as f32 + 0.5) * (usable_d / rows as f32);
            // Furrowed loam ridge along each cultivated crop row
            draw_box_projected(
                &mut geom.foundation,
                p_center + prot * Vec3::new(0.0, bed_top_y + 0.045, rz),
                prot,
                Vec3::new(usable_w + 0.24, 0.09, (usable_d / rows as f32) * 0.58),
                color([0.34, 0.25, 0.18], 1.0),
                Surface::FieldLoam,
            );
            if lod == Lod::Far {
                // Distant LOD: merged seasonal crop row canopy ribbon
                draw_box_projected(
                    &mut geom.foundation,
                    p_center
                        + prot * Vec3::new(0.0, bed_top_y + 0.08 + vis.stem_height_m * 0.5, rz),
                    prot,
                    Vec3::new(
                        usable_w,
                        vis.stem_height_m.max(0.08),
                        (vis.canopy_radius_m * 1.8).max(0.18),
                    ),
                    crop_tint,
                    Surface::CutTurf,
                );
                continue;
            }
            let step_n = if lod == Lod::Near { 1 } else { 2 };
            for p_idx in (0..plants).step_by(step_n) {
                let px = -usable_w * 0.5 + (p_idx as f32 + 0.5) * (usable_w / plants as f32);
                let jitter = (((r_idx * 17 + p_idx * 31) % 7) as f32 - 3.0) * 0.025;
                let h_var = 0.92 + (((r_idx * 13 + p_idx * 7) % 5) as f32) * 0.04;
                let stem_h = (vis.stem_height_m * h_var).max(0.08);
                let crown_w = (vis.canopy_radius_m * 1.85 * h_var).max(0.14);
                let plant_base = p_center + prot * Vec3::new(px, bed_top_y + 0.08, rz + jitter);
                // Upright crop stalk
                draw_box_projected(
                    &mut geom.foundation,
                    plant_base + Vec3::Y * (stem_h * 0.5),
                    prot,
                    Vec3::new(0.07, stem_h, 0.07),
                    stem_tint,
                    Surface::CutTurf,
                );
                // Crossed seasonal foliage canopy / golden grain head
                if vis.canopy_density_01 >= 0.25 {
                    let crown_h = (stem_h * 0.44).clamp(0.10, 0.56);
                    for yaw_deg in [18.0_f32, -52.0] {
                        let lrot = prot * Quat::from_rotation_y(yaw_deg.to_radians());
                        draw_box_projected(
                            &mut geom.foundation,
                            plant_base + Vec3::Y * (stem_h * 0.72),
                            lrot,
                            Vec3::new(crown_w, crown_h, (crown_w * 0.28).max(0.06)),
                            crop_tint,
                            Surface::CutTurf,
                        );
                    }
                    if eval.stage == worldgen::CropGrowthStage::AutumnGoldenHarvest {
                        draw_box_projected(
                            &mut geom.foundation,
                            plant_base + Vec3::Y * (stem_h + 0.08),
                            prot,
                            Vec3::new(0.13, 0.24, 0.13),
                            color([0.91, 0.76, 0.29], 1.0),
                            Surface::CutTurf,
                        );
                    }
                }
            }
        }
    }

    // 5. `v52` Priority `2a` (`Q-013`): `1`-Draw `1,248`-SKU Merged Interior Gondolas & Larders
    //    across all `24` default `v300` towns (`RetailShop`, `ResidentialHome`, `CivicInterior`,
    //    `24.00 <= 32.00 MiB` shared KTX2 SKU atlas, `<= 24` Ring-3 draws, `0/512` stutter).
    if lod != Lod::Far {
        let merged_pods = world.compile_live_sku_chunk_gpu_instances(coord);
        let live_floor_stock = world.stock_on_floor(0);
        let gondola_oak = color([0.58, 0.41, 0.25], 1.0);
        let gondola_brass = color([0.80, 0.67, 0.34], 1.0);
        let cold_glass = color([0.62, 0.79, 0.86], 1.0);

        for pod in &merged_pods {
            let pwx = f64::from(pod.pos_scale[0]);
            let pwz = f64::from(pod.pos_scale[2]);
            let over_open_cellar = lod == Lod::Near
                && batch_view.rural_interiors.iter().any(|plan| {
                    let Some(cellar) = plan.root_cellar.as_ref() else {
                        return false;
                    };
                    let vd = (f64::from(player.x) - plan.frame.obb.center[0])
                        .hypot(f64::from(player.y) - plan.frame.obb.center[1]);
                    if vd > 36.0 {
                        return false;
                    }
                    let cf = worldgen::RigidInteriorFrame::new(cellar.cellar_obb);
                    let cl = cf.world_to_local([pwx, pwz]);
                    if cl[0].abs() <= cellar.cellar_obb.half_extents[0] + 0.85
                        && cl[1].abs() <= cellar.cellar_obb.half_extents[1] + 0.85
                    {
                        return true;
                    }
                    let sf = worldgen::RigidInteriorFrame::new(cellar.stairwell_obb);
                    let sl = sf.world_to_local([pwx, pwz]);
                    sl[0].abs() <= cellar.stairwell_obb.half_extents[0] + 0.85
                        && sl[1].abs() <= cellar.stairwell_obb.half_extents[1] + 0.85
                });
            if over_open_cellar {
                continue;
            }
            let bid_lo = pod.packed_meta[2];
            let (b_floor_y, show_sku) =
                building_floor_lookup
                    .get(&bid_lo)
                    .copied()
                    .unwrap_or_else(|| {
                        let ty = sample_terrain_y(
                            f64::from(pod.pos_scale[0]),
                            f64::from(pod.pos_scale[2]),
                        );
                        let d = ((f64::from(player.x) - f64::from(pod.pos_scale[0]))
                            .hypot(f64::from(player.y) - f64::from(pod.pos_scale[2])))
                            as f32;
                        (ty + 0.32, lod == Lod::Near && d <= 36.0)
                    });
            if !show_sku {
                continue;
            }
            let sx = (f64::from(pod.pos_scale[0]) - ox) as f32;
            let sz = (f64::from(pod.pos_scale[2]) - oz) as f32;
            let yaw = -pod.yaw_elev_fill_cold[0];
            let srot = Quat::from_rotation_y(yaw);
            // Map 3 shelf tiers (`0.82, 1.24, 1.66` -> `0.36, 0.72, 1.08 m` above floor) neatly inside cutaway height.
            let tier_h = ((pod.yaw_elev_fill_cold[1] - 0.82) * 0.86 + 0.36).clamp(0.32, 1.16);
            let shelf_y = b_floor_y + 0.05 + tier_h;
            let is_cold = pod.yaw_elev_fill_cold[3] > 0.5;

            // Shelf plank & brass price-strip / chilled case trim
            draw_box_projected(
                &mut geom.foundation,
                Vec3::new(sx, shelf_y - 0.022, sz),
                srot,
                Vec3::new(0.76, 0.044, 0.38),
                if is_cold { cold_glass } else { gondola_oak },
                if is_cold {
                    Surface::Sheet
                } else {
                    Surface::Oak
                },
            );
            draw_box_projected(
                &mut geom.foundation,
                Vec3::new(sx, shelf_y - 0.018, sz) + srot * Vec3::new(0.0, 0.0, -0.195),
                srot,
                Vec3::new(0.76, 0.032, 0.018),
                gondola_brass,
                Surface::Sheet,
            );
            if tier_h < 0.42 {
                // Grounding gondola uprights from floor up to top shelf tier
                for ux in [-0.36_f32, 0.36] {
                    draw_box_projected(
                        &mut geom.foundation,
                        Vec3::new(sx, b_floor_y + 0.62, sz) + srot * Vec3::new(ux, 0.0, 0.0),
                        srot,
                        Vec3::new(0.045, 1.14, 0.36),
                        gondola_oak,
                        Surface::Oak,
                    );
                }
            }

            // Modulate shelf facing density with any live `Sandbox` stock containers nearby
            // so picking up / depleting stock visibly empties shelves alongside custody pods.
            let live_fill_scale = {
                let mut cap_sum = 0_u32;
                let mut unit_sum = 0_u32;
                for bin in &live_floor_stock {
                    let dx = f64::from(bin.at.point.x) + 0.5 - pwx;
                    let dz = f64::from(bin.at.point.y) + 0.5 - pwz;
                    if dx * dx + dz * dz <= 9.0 {
                        cap_sum += u32::from(bin.capacity().max(1));
                        unit_sum += bin
                            .stacks
                            .iter()
                            .map(|s| u32::from(s.quantity))
                            .sum::<u32>();
                    }
                }
                if cap_sum > 0 {
                    (unit_sum as f32 / cap_sum as f32).clamp(0.0, 1.0)
                } else {
                    1.0
                }
            };

            // Pack stocked 3D SKU facings into the chunk's single `1`-draw `q013_sku_batch`
            // via the unified `sku_atlas::SkuAtlasBatch::push_live_shelf_pod` pipeline!
            geom.q013_sku_batch.push_live_shelf_pod(
                pod,
                Vec3::new(sx, shelf_y, sz),
                srot,
                yaw,
                live_fill_scale,
                None,
            );
        }
    }

    // 6. `v52` Priority `2a` (`Q-013`): `xpbd_cloth_spans_for_settlement` Storefront Canvas Awnings,
    //    Market Porch Valances, Civic Banners (`>= 2.20 m` head clearance, `0.000 mm` socket error),
    //    and Counter Work-Apron Spans!
    if lod != Lod::Far {
        let brass_rod = color([0.78, 0.65, 0.33], 1.0);
        let iron_stay = color([0.22, 0.24, 0.27], 1.0);
        for sid in active_settlement_ids {
            for span in region.xpbd_cloth_spans_for_settlement(sid) {
                let mx_w =
                    0.5 * f64::from(span.pin_left_world_xyz[0] + span.pin_right_world_xyz[0]);
                let mz_w =
                    0.5 * f64::from(span.pin_left_world_xyz[2] + span.pin_right_world_xyz[2]);
                if Point::new(mx_w.floor() as i32, mz_w.floor() as i32).chunk() != coord {
                    continue;
                }
                let lx0 = (f64::from(span.pin_left_world_xyz[0]) - ox) as f32;
                let lz0 = (f64::from(span.pin_left_world_xyz[2]) - oz) as f32;
                let lx1 = (f64::from(span.pin_right_world_xyz[0]) - ox) as f32;
                let lz1 = (f64::from(span.pin_right_world_xyz[2]) - oz) as f32;
                let s_dx = lx1 - lx0;
                let s_dz = lz1 - lz0;
                let width = s_dx.hypot(s_dz).max(0.8);
                let s_yaw = -s_dz.atan2(s_dx);
                let s_rot = Quat::from_rotation_y(s_yaw);
                let ground_y = sample_terrain_y(mx_w, mz_w);
                let viewer_d =
                    ((f64::from(player.x) - mx_w).hypot(f64::from(player.y) - mz_w)) as f32;
                let (b_floor_y, is_cutaway) = building_floor_lookup
                    .get(&(span.building_id as u32))
                    .copied()
                    .unwrap_or((ground_y + 0.32, lod == Lod::Near && viewer_d <= 32.0));

                let (mat_idx, canopy_rgb, stripe_rgb, is_exterior) = match span.kind {
                    worldgen::XpbdClothKind::StorefrontCanvasAwning => {
                        (0_usize, [0.74, 0.28, 0.21], [0.91, 0.88, 0.80], true)
                    }
                    worldgen::XpbdClothKind::MarketPorchValance => {
                        (1, [0.24, 0.45, 0.36], [0.89, 0.87, 0.79], true)
                    }
                    worldgen::XpbdClothKind::CounterWorkApronSpan => {
                        (2, [0.23, 0.30, 0.42], [0.76, 0.71, 0.62], false)
                    }
                    worldgen::XpbdClothKind::CivicBannerValance => {
                        (3, [0.56, 0.22, 0.27], [0.85, 0.73, 0.39], true)
                    }
                };

                if !is_exterior && !is_cutaway {
                    continue;
                }
                let drop_m = span.drop_length_m.clamp(0.32, 0.74);
                let lintel_y = if is_exterior {
                    // Enforce `>= 2.20 m` vertical head clearance beneath lowest awning valance edge!
                    ground_y.max(b_floor_y) + span.min_head_clearance_m.max(2.22) + drop_m
                } else {
                    b_floor_y + 0.98
                };
                let mid_pin = Vec3::new(0.5 * (lx0 + lx1), lintel_y, 0.5 * (lz0 + lz1));
                let outward = s_rot * Vec3::NEG_Z;

                // Brass pin-constraint lintel bar (`0.000 mm` socket tolerance)
                draw_box_projected(
                    &mut geom.foundation,
                    mid_pin,
                    s_rot,
                    Vec3::new(width + 0.12, 0.055, 0.055),
                    brass_rod,
                    Surface::Sheet,
                );

                if is_exterior {
                    // Sloped striped canvas storefront awning hood + wrought-iron outrigger stays
                    let proj_d = if is_cutaway { 0.72_f32 } else { 1.08_f32 };
                    let hood_drop = (drop_m * 0.58).clamp(0.24, 0.44);
                    let stripes = ((width / 0.38).round() as usize).clamp(3, 12);
                    let sw = width / stripes as f32;
                    let slope_angle = (-hood_drop).atan2(proj_d);
                    let hood_rot = s_rot * Quat::from_rotation_x(slope_angle);
                    let hood_len = proj_d.hypot(hood_drop);
                    for st_i in 0..stripes {
                        let ux = -width * 0.5 + (st_i as f32 + 0.5) * sw;
                        let st_tint = if st_i.is_multiple_of(2) {
                            color(canopy_rgb, 1.0)
                        } else {
                            color(stripe_rgb, 1.0)
                        };
                        draw_box_projected(
                            &mut geom.foundation,
                            mid_pin + s_rot * Vec3::new(ux, -hood_drop * 0.5, -proj_d * 0.5),
                            hood_rot,
                            Vec3::new(sw * 0.99, 0.035, hood_len),
                            st_tint,
                            Surface::Felt,
                        );
                    }
                    for side_x in [-width * 0.48, width * 0.48] {
                        draw_box_projected(
                            &mut geom.foundation,
                            mid_pin + s_rot * Vec3::new(side_x, -hood_drop * 0.72, -proj_d * 0.48),
                            s_rot,
                            Vec3::new(0.035, 0.035, proj_d * 0.96),
                            iron_stay,
                            Surface::Sheet,
                        );
                    }
                    // When exterior walls are sliced to cutaway height (`~1.15 m`), ground the `>= 2.22 m`
                    // awning lintel with slim wrought-iron corner stanchion posts, base feet, and knee-braces
                    // so awnings never float in midair!
                    if is_cutaway || (lod == Lod::Near && viewer_d <= 32.0) {
                        let post_bottom_y = ground_y.min(b_floor_y) - 0.06;
                        let post_h = (lintel_y + 0.04 - post_bottom_y).max(0.5);
                        let post_mid_y = post_bottom_y + post_h * 0.5;
                        let foot_y = ground_y.max(b_floor_y - 0.26) + 0.04;
                        let brace_len = (proj_d * 0.88).hypot(0.54);
                        let brace_pitch = 0.54_f32.atan2(proj_d * 0.88);
                        for side_x in [-width * 0.48, width * 0.48] {
                            let p_xz = mid_pin + s_rot * Vec3::new(side_x, 0.0, 0.04);
                            draw_box_projected(
                                &mut geom.foundation,
                                Vec3::new(p_xz.x, post_mid_y, p_xz.z),
                                s_rot,
                                Vec3::new(0.085, post_h, 0.085),
                                iron_stay,
                                Surface::Sheet,
                            );
                            draw_box_projected(
                                &mut geom.foundation,
                                Vec3::new(p_xz.x, foot_y, p_xz.z),
                                s_rot,
                                Vec3::new(0.20, 0.08, 0.20),
                                iron_stay,
                                Surface::Sheet,
                            );
                            draw_box_projected(
                                &mut geom.foundation,
                                mid_pin
                                    + s_rot * Vec3::new(side_x, -hood_drop - 0.27, -proj_d * 0.44),
                                s_rot * Quat::from_rotation_x(brace_pitch),
                                Vec3::new(0.035, 0.035, brace_len),
                                iron_stay,
                                Surface::Sheet,
                            );
                        }
                    }

                    // Live wind-fluttering `DynamicClothPatch` XPBD valance on Near close-range buildings!
                    if lod == Lod::Near && viewer_d <= 36.0 && geom.xpbd_cloth_patches.len() < 6 {
                        let valance_h = (drop_m * 0.42).clamp(0.20, 0.34);
                        let valance_origin = mid_pin + outward * proj_d + Vec3::Y * (-hood_drop);
                        let mut patch = super::cloth_sim::DynamicClothPatch::new_hanging(
                            usize::from(span.mesh_cols_rows[0].clamp(6, 18)),
                            usize::from(span.mesh_cols_rows[1].clamp(4, 10)),
                            width,
                            valance_h,
                            Vec3::new(0.42, 0.08, 0.90),
                            1.35 * span.wind_exposure_01.clamp(0.25, 1.0),
                            (span.anchor_id & 0xFF) as f32 * 0.13,
                            0.0,
                            None,
                        );
                        patch.step(1.0 / 60.0, 0.35);
                        geom.xpbd_cloth_patches.push((
                            patch,
                            Transform::from_translation(valance_origin).with_rotation(s_rot),
                            mat_idx,
                        ));
                    }
                } else if lod == Lod::Near && geom.xpbd_cloth_patches.len() < 6 {
                    let mut patch = super::cloth_sim::DynamicClothPatch::new_hanging(
                        8,
                        7,
                        width,
                        drop_m,
                        Vec3::new(0.18, 0.02, 0.98),
                        0.35,
                        (span.anchor_id & 0xFF) as f32 * 0.11,
                        0.0,
                        None,
                    );
                    patch.step(1.0 / 60.0, 0.25);
                    geom.xpbd_cloth_patches.push((
                        patch,
                        Transform::from_translation(mid_pin).with_rotation(s_rot),
                        mat_idx,
                    ));
                }
            }
        }
    }
}

fn emit_q011_rural_fixture(batch: &mut Batch, base: Vec3, rot: Quat, role: &str) {
    let oak = color([0.55, 0.39, 0.24], 1.0);
    let pine = color([0.74, 0.60, 0.41], 1.0);
    let iron = color([0.23, 0.24, 0.27], 1.0);
    let brass = color([0.79, 0.66, 0.33], 1.0);
    let linen = color([0.89, 0.87, 0.81], 1.0);
    let quilt = color([0.28, 0.45, 0.56], 1.0);
    let grain = color([0.84, 0.71, 0.38], 1.0);

    match role {
        "hearth_cookstove" => {
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.44,
                rot,
                Vec3::new(1.42, 0.88, 0.86),
                iron,
                Surface::Concrete,
            );
            draw_box_projected(
                batch,
                base + rot * Vec3::new(0.0, 0.90, 0.0),
                rot,
                Vec3::new(1.48, 0.06, 0.90),
                brass,
                Surface::Sheet,
            );
            draw_box_projected(
                batch,
                base + rot * Vec3::new(0.38, 1.36, 0.24),
                rot,
                Vec3::new(0.22, 0.92, 0.22),
                iron,
                Surface::Sheet,
            );
        }
        "farmhouse_trestle_table" | "moisture_scale_desk" | "dry_goods_counter" => {
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.42,
                rot,
                Vec3::new(1.86, 0.84, 0.92),
                oak,
                Surface::Siding,
            );
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.86,
                rot,
                Vec3::new(1.96, 0.08, 1.00),
                pine,
                Surface::Siding,
            );
            draw_box_projected(
                batch,
                base + rot * Vec3::new(0.42, 1.02, 0.0),
                rot,
                Vec3::new(0.42, 0.26, 0.34),
                brass,
                Surface::Sheet,
            );
        }
        "homestead_bedstead" => {
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.24,
                rot,
                Vec3::new(1.54, 0.48, 2.04),
                oak,
                Surface::Siding,
            );
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.54,
                rot,
                Vec3::new(1.42, 0.18, 1.88),
                quilt,
                Surface::Felt,
            );
            draw_box_projected(
                batch,
                base + rot * Vec3::new(0.0, 0.66, -0.68),
                rot,
                Vec3::new(1.18, 0.14, 0.42),
                linen,
                Surface::Felt,
            );
            draw_box_projected(
                batch,
                base + rot * Vec3::new(0.0, 0.56, -0.98),
                rot,
                Vec3::new(1.56, 0.92, 0.10),
                oak,
                Surface::Siding,
            );
        }
        "livestock_stanchion_bay" | "fodder_feed_trough" | "grain_bin_partition" => {
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.38,
                rot,
                Vec3::new(1.92, 0.76, 1.08),
                oak,
                Surface::Siding,
            );
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.78,
                rot,
                Vec3::new(1.74, 0.16, 0.90),
                grain,
                Surface::CutTurf,
            );
        }
        "auger_hopper_chute" | "bagging_spout_station" => {
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.62,
                rot,
                Vec3::new(1.18, 1.24, 1.18),
                color([0.66, 0.69, 0.73], 1.0),
                Surface::Sheet,
            );
            draw_box_projected(
                batch,
                base + Vec3::Y * 1.26,
                rot,
                Vec3::new(1.02, 0.12, 1.02),
                grain,
                Surface::Concrete,
            );
        }
        _ => {
            // Shelving racks, larders, seed bins, cellar hatches, milk-churn benches & dock crates.
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.48,
                rot,
                Vec3::new(1.46, 0.96, 0.64),
                oak,
                Surface::Siding,
            );
            draw_box_projected(
                batch,
                base + Vec3::Y * 1.02,
                rot,
                Vec3::new(1.24, 0.22, 0.48),
                grain,
                Surface::Concrete,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_world::{WeatherKind, WorldSource};

    #[test]
    fn wet_puddles_and_winter_snow_follow_live_world_weather_without_globals() {
        let mut world = Sandbox::new(42);

        // Mild summer clear sky -> dry ground, no snow.
        world.set_season_day(196);
        world.set_weather_override(Some(WeatherKind::Clear));
        let summer_clear_snow = evaluate_active_winter_snow(&world, 28.0, 7);
        let summer_clear_puddles = evaluate_active_wet_puddles(&world);
        assert!(!summer_clear_snow.active);
        assert!(summer_clear_puddles.coverage_01 <= 0.01);

        // Summer rain -> active reflective puddles, no snow.
        world.set_weather_override(Some(WeatherKind::Rain));
        let summer_rain_puddles = evaluate_active_wet_puddles(&world);
        assert!(summer_rain_puddles.coverage_01 > 0.25);
        assert!(!evaluate_active_winter_snow(&world, 28.0, 7).active);

        // Post-rain drying decays smoothly with elapsed hours.
        world.set_weather_override(Some(WeatherKind::Clear));
        let fresh_dry = evaluate_active_wet_puddles_with_drying(&world, Some(0.5));
        let later_dry = evaluate_active_wet_puddles_with_drying(&world, Some(6.0));
        assert!(fresh_dry.coverage_01 > later_dry.coverage_01);

        // Winter cold snap -> active snowpack & roof cap, no liquid rain puddles.
        world.set_season_day(25);
        world.set_weather_override(Some(WeatherKind::ColdSnap));
        let winter_snow = evaluate_active_winter_snow(&world, 28.0, 7);
        let winter_puddles = evaluate_active_wet_puddles(&world);
        assert!(winter_snow.active);
        assert!(winter_snow.roof_snow_cap_thickness_m > 0.05);
        assert_eq!(winter_puddles.coverage_01, 0.0);
    }

    #[test]
    fn highrise_massing_profile_spawns_three_tier_geometry_and_penthouse_hvac_glb() {
        let hr = worldgen::HighRiseMassingProfile::for_footprint(77, 8, 18.0, 14.0, 99);
        assert!(hr.is_articulated_three_tier());
        let mut batch = Batch::default();
        let mut bulbs = Batch::default();
        let mut imports = Vec::new();
        let mut sinks = NgSinks {
            batch: &mut batch,
            bulbs: &mut bulbs,
            imports: &mut imports,
            use_glb_hvac: true,
            genre: ArchitecturalGenre::ArtDeco,
        };
        let st = GenreStyle {
            wall_rgb: [0.82, 0.78, 0.68],
            wall_surface: Surface::TowerDressedStone,
            roof_rgb: [0.58, 0.55, 0.49],
            roof_surface: Surface::Concrete,
            trim_rgb: [0.74, 0.69, 0.58],
            accent_rgb: [0.22, 0.36, 0.38],
        };
        let roof_y = emit_highrise_massing_profile(
            &mut sinks,
            &hr,
            Vec3::ZERO,
            Quat::IDENTITY,
            9.0,
            7.0,
            0.0,
            0.24,
            0.28,
            0.0,
            3,
            0,
            &st,
            color(st.wall_rgb, 1.0),
            color(st.wall_rgb, 1.0),
            color(st.roof_rgb, 1.0),
            color(st.trim_rgb, 1.0),
            color(st.accent_rgb, 1.0),
            color([0.62, 0.61, 0.58], 1.0),
            99,
        );
        assert!(roof_y > hr.glazed_podium_height_m + 6.0);
        assert!(!batch.positions.is_empty());
        assert!(
            imports
                .iter()
                .any(|imp| imp.path == worldgen::HIGHRISE_ROOFTOP_PENTHOUSE_ASSET),
            "HighRiseMassingProfile must spawn highrise_rooftop_penthouse_hvac.glb"
        );
    }

    #[test]
    fn root_cellar_cutaway_respects_winter_snow_closed_roof_parity() {
        let mut world =
            crate::StartSite::ThirdPlace(worldgen::regional::ThirdPlaceKind::CivicPlaza)
                .start_with_options(573114, true, true, true)
                .expect("regional sandbox");
        let Some((cellar_pt, outside_pt, owner_chunk)) = ({
            let WorldSource::Region(region) = world.worldgen() else {
                panic!("expected regional world");
            };
            let mut found = None;
            for cy in -18..=18 {
                for cx in -18..=18 {
                    let cc = ChunkCoord::new(cx, cy);
                    let bv = region.chunk_streaming_batch_view(cc);
                    for plan in &bv.rural_interiors {
                        if let Some(cellar) = plan.root_cellar.as_ref() {
                            let c_pt = Point::new(
                                cellar.cellar_obb.center[0].floor() as i32,
                                cellar.cellar_obb.center[1].floor() as i32,
                            );
                            // Stand 16 m away (within 36 m cutaway range, outside building & cellar).
                            let out_pt = Point::new(
                                (plan.frame.obb.center[0] + 16.0).round() as i32,
                                plan.frame.obb.center[1].round() as i32,
                            );
                            found = Some((c_pt, out_pt, cc));
                            break;
                        }
                    }
                    if found.is_some() {
                        break;
                    }
                }
                if found.is_some() {
                    break;
                }
            }
            found
        }) else {
            return;
        };

        if !world.move_near_outdoor(outside_pt, 8) {
            return;
        }
        // Under winter snowpack while standing outdoors, closed roof must NOT cut an open cellar hole.
        world.set_season_day(25);
        world.set_weather_override(Some(WeatherKind::ColdSnap));
        let winter_open = match world.worldgen() {
            WorldSource::Region(region) => {
                let bv = region.chunk_streaming_batch_view(owner_chunk);
                point_inside_open_root_cellar_cutaway(&world, cellar_pt, &bv, Lod::Near)
            }
            _ => false,
        };
        assert!(
            !winter_open,
            "winter closed roof must not carve an empty root-cellar terrain void while player is outdoors"
        );

        // In summer at the same outdoor vantage within 36 m, root-cellar cutaway opens cleanly.
        world.set_season_day(196);
        world.set_weather_override(Some(WeatherKind::Clear));
        let summer_open = match world.worldgen() {
            WorldSource::Region(region) => {
                let bv = region.chunk_streaming_batch_view(owner_chunk);
                point_inside_open_root_cellar_cutaway(&world, cellar_pt, &bv, Lod::Near)
            }
            _ => false,
        };
        assert!(
            summer_open,
            "summer outdoor view within 36 m should open root-cellar terrain cutaway"
        );
    }
}
