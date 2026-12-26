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
    regional::{
        NonGridBuilding, NonGridBuildingRole, NonGridFixtureAnchor, NonGridFixtureKind,
        NonGridInteriorFixtures, NonGridParcel, NonGridTypology, ParcelUse, RegionalWorld,
    },
};

use super::{
    Batch, ChunkGeometry, FLOOR, Lod, Surface, Tint, ViewAssets, color, ground_rel,
    surfaces::SurfaceProjection, terrain_surface_y, terrain_y,
};

/// Marks the above-plinth exterior shell of a `Lod::Near` `v400` `NonGridBuilding` so
/// `update_cutaway` can toggle its visibility instantaneously (`0.002 ms`, `0` chunk rebuilds).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct NonGridShellPiece(pub u64);

/// Marks the active furnished interior root spawned by [`sync_active_non_grid_interior`].
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveNonGridInteriorRoot(pub u64);

/// Marks the ISO-only cutaway poché wall caps of a rotated interior (`OakAndBrassTavern`, etc.)
/// so [`sync_active_non_grid_interior`] hides them instantaneously in `ArchVizPerspective`.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RotatedInteriorCutawayPiece;

/// Marks the ArchViz-only full-height interior walls, glazed windows, exposed timber ceiling,
/// exterior roof, brass sconces, and warm lights of a rotated interior (`0` allocations on toggle).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RotatedInteriorArchVizPiece;

/// Interior perimeter wall thickness (metres) shared with ArchViz camera framing.
pub const NON_GRID_WALL_THICKNESS_M: f32 = 0.18;
/// Matte charcoal-black LINDEN architectural wall-poché section cap albedo (`0` new materials).
const LINDEN_POCHE_RGB: [f32; 3] = [0.022, 0.024, 0.028];
/// Ultra-matte non-wet, non-snow PBR surface for LINDEN charcoal poché wall section caps (`G6` safe).
const LINDEN_POCHE_SURFACE: Surface = Surface::CinemaCloth;
/// Stepped camera-facing cutaway perimeter wall height (metres) in orthographic ISO interior views.
pub(crate) const NON_GRID_ISO_CUTAWAY_WALL_H: f32 = 0.96;
/// Raised back/side cutaway perimeter wall height (metres) in orthographic ISO interior views.
pub(crate) const NON_GRID_ISO_BACK_WALL_H: f32 = 1.46;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NonGridInteriorKey {
    pub seed: u64,
    pub version: u32,
    pub building_id: u64,
    pub level: i8,
    pub archviz: bool,
    pub force_exterior: bool,
}

#[derive(Resource, Default)]
pub struct ActiveNonGridInterior {
    pub key: Option<NonGridInteriorKey>,
    pub entity: Option<Entity>,
    pub anchor_origin: Option<Point>,
    pub render_origin: Option<Point>,
    pub fixture_count: usize,
}

/// Deterministic floor-to-floor storey height shared across exterior massing, active interior
/// envelopes, interior lighting, and ArchViz camera framing.
pub fn non_grid_storey_height(b: &NonGridBuilding) -> f32 {
    let jitter_sh = (((b.style_hash >> 19) & 0x1f) as f32 / 31.0 - 0.5) * 0.16;
    let max_h = if b.use_kind == ParcelUse::Industrial {
        3.95
    } else {
        3.30
    };
    (datum_storey_height(b) + jitter_sh).clamp(2.62, max_h)
}

fn non_grid_obb_terrain_minmax(world: &Sandbox, b: &NonGridBuilding) -> (f32, f32) {
    let anchor = Point::new(
        b.obb.center[0].floor() as i32,
        b.obb.center[1].floor() as i32,
    );
    if !super::terrain_active(world, anchor) {
        return (0.0, 0.0);
    }
    let ox = f64::from(anchor.x);
    let oz = f64::from(anchor.y);
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for pt in b.sample_points() {
        let ty = terrain_y(world, anchor, (pt[0] - ox) as f32, (pt[1] - oz) as f32);
        min_y = min_y.min(ty);
        max_y = max_y.max(ty);
    }
    if !min_y.is_finite() || !max_y.is_finite() {
        (0.0, 0.0)
    } else {
        (min_y, max_y)
    }
}

/// Authoritative world-space base elevation for floor `level` of `b`, kept above sloped hillside
/// terrain across the full footprint (`max_obb_terrain_y + 0.24 + level * storey_h`).
pub fn non_grid_floor_y(world: &Sandbox, b: &NonGridBuilding, level: i8) -> f32 {
    let (_, max_ty) = non_grid_obb_terrain_minmax(world, b);
    max_ty + 0.24 + f32::from(level.max(0)) * non_grid_storey_height(b)
}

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
        ParcelUse::Industrial => (base + 0.62).clamp(3.30, 3.85),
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
        .chain(world.active_building_plan().map(|plan| plan.id))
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
            // Overlap vertical AO bands by `0.02–0.03 m` so grazing rasterization never leaks
            // hairline white sky-cracks across facades or inter-storey joints (`D1`).
            let bands = [
                (y0 - 0.02, y_plinth + 0.015, 0.66_f32, 0.97_f32),
                (y_plinth - 0.015, y_eave + 0.015, 0.97_f32, 1.00_f32),
                (y_eave - 0.015, y1 + 0.02, 1.00_f32, 0.76_f32),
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
            let dy0 = Vec3::Y * -0.02;
            let dy1 = Vec3::Y * (h + 0.02);
            let t0 = mul_tint(tint, 0.68);
            let t1 = mul_tint(tint, 0.94);
            batch.projected_surface_face_colors(
                [p0 + dy0, p1 + dy0, p1 + dy1, p0 + dy1],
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

/// Authentic `0.20 m` recessed architectural window reveal depth (`0.16–0.22 m` target band)
/// from outer stone/masonry jamb face back to the recessed glazing plane (`lz = 0.020 m`).
pub(crate) const FACADE_WINDOW_REVEAL_DEPTH_M: f32 = 0.20;
/// Outward projection (`+5.5 cm`, `4–6 cm` target band) of the weathered sloped stone sill
/// beyond the outer jamb reveal face, paired with a dark under-sill shadow drip groove.
pub(crate) const FACADE_WINDOW_SILL_PROJECTION_M: f32 = 0.055;
/// Recessed glazing Z offset off the outer wall face (`0.220 - 0.020 = 0.200 m` reveal pocket).
pub(crate) const FACADE_WINDOW_GLASS_OFFSET_M: f32 = 0.020;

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
    stoop_skirt: f32,
    lamp_bulbs: &mut Batch,
) {
    let grammar = facade_grammar_for(genre);
    // Warm-varied linear-safe interior glazing tints so recessed `Surface::FacadeGlass` panes
    // read as deep, inhabited rooms with warm-amber & cool-sky reflection breakup instead of flat grey.
    let win_palette = [
        color([0.07, 0.11, 0.17], 1.0),
        color([0.11, 0.16, 0.23], 1.0),
        color([0.28, 0.21, 0.12], 1.0),
        color([0.09, 0.13, 0.19], 1.0),
        color([0.19, 0.22, 0.26], 1.0),
        color([0.24, 0.19, 0.13], 1.0),
        color([0.38, 0.28, 0.16], 1.0),
    ];
    let shop_glass = color([0.08, 0.12, 0.18], 1.0);
    let shop_transom = color([0.42, 0.31, 0.18], 1.0);
    let frame_dark = match grammar {
        FacadeGrammar::TimberCraft => mul_tint(trim, 0.56),
        FacadeGrammar::Industrial => color([0.11, 0.13, 0.16], 1.0),
        _ => color([0.14, 0.16, 0.19], 1.0),
    };
    let soffit_shadow = mul_tint(frame_dark, 0.34);
    let cheek_shadow = mul_tint(frame_dark, 0.54);
    let drip_shadow = mul_tint(frame_dark, 0.42);
    let reveal_outer = FACADE_WINDOW_GLASS_OFFSET_M + FACADE_WINDOW_REVEAL_DEPTH_M;
    let sill_total_d = reveal_outer + FACADE_WINDOW_SILL_PROJECTION_M;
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
        // Genre-authentic facade articulation: bold `0.25–0.35 m` projecting stone cornices,
        // belt courses, and corner pilasters paired with `FacadeWeatheringMaterial` exterior walls.
        let full_h = storeys as f32 * storey_h;
        match grammar {
            FacadeGrammar::HistoricClassical => {
                for sx in [-span * 0.5 + 0.20, span * 0.5 - 0.20] {
                    place_pbr(
                        batch,
                        sx,
                        full_h * 0.5,
                        0.09,
                        Vec3::new(0.40, full_h, 0.18),
                        sill,
                        Surface::ResidentialLimestone,
                    );
                }
                for st_i in 1..storeys {
                    place_pbr(
                        batch,
                        0.0,
                        st_i as f32 * storey_h,
                        0.12,
                        Vec3::new(span + 0.34, 0.26, 0.24),
                        sill,
                        Surface::ResidentialLimestone,
                    );
                }
                // Bold `0.34 m` crown entablature cornice + stepped soffit + dentil frieze.
                place_pbr(
                    batch,
                    0.0,
                    full_h - 0.08,
                    0.18,
                    Vec3::new(span + 0.56, 0.34, 0.38),
                    sill,
                    Surface::ResidentialLimestone,
                );
                place_pbr(
                    batch,
                    0.0,
                    full_h - 0.30,
                    0.11,
                    Vec3::new(span + 0.32, 0.14, 0.22),
                    mul_tint(sill, 0.86),
                    Surface::ResidentialLimestone,
                );
                let dentils = ((span - 0.6) / 0.72).floor().max(2.0) as i32;
                for di in 0..=dentils {
                    let dx = -(span - 0.7) * 0.5 + (span - 0.7) * (di as f32 / dentils as f32);
                    place(
                        batch,
                        dx,
                        full_h - 0.42,
                        0.12,
                        Vec3::new(0.16, 0.16, 0.22),
                        mullion,
                    );
                }
            }
            FacadeGrammar::ArtDeco => {
                for sx in [-span * 0.5 + 0.24, span * 0.5 - 0.24] {
                    place_pbr(
                        batch,
                        sx,
                        full_h * 0.5 + 0.16,
                        0.11,
                        Vec3::new(0.46, full_h + 0.32, 0.22),
                        sill,
                        Surface::ResidentialLimestone,
                    );
                }
                if storeys >= 2 {
                    place_pbr(
                        batch,
                        0.0,
                        storey_h,
                        0.13,
                        Vec3::new(span + 0.32, 0.28, 0.26),
                        sill,
                        Surface::ResidentialLimestone,
                    );
                }
                place_pbr(
                    batch,
                    0.0,
                    full_h - 0.08,
                    0.16,
                    Vec3::new(span + 0.44, 0.34, 0.32),
                    sill,
                    Surface::ResidentialLimestone,
                );
            }
            FacadeGrammar::Industrial => {
                for sx in [-span * 0.5 + 0.22, span * 0.5 - 0.22] {
                    place(
                        batch,
                        sx,
                        full_h * 0.5,
                        0.09,
                        Vec3::new(0.44, full_h, 0.18),
                        frame_dark,
                    );
                }
                place(
                    batch,
                    0.0,
                    full_h - 0.10,
                    0.14,
                    Vec3::new(span + 0.36, 0.28, 0.28),
                    frame_dark,
                );
            }
            FacadeGrammar::TimberCraft => {
                if storeys >= 2 {
                    place(
                        batch,
                        0.0,
                        storey_h,
                        0.11,
                        Vec3::new(span + 0.28, 0.22, 0.22),
                        sill,
                    );
                }
                place(
                    batch,
                    0.0,
                    full_h - 0.08,
                    0.15,
                    Vec3::new(span + 0.40, 0.26, 0.32),
                    sill,
                );
            }
            FacadeGrammar::Modernist => {
                for st_i in 1..storeys {
                    place(
                        batch,
                        0.0,
                        st_i as f32 * storey_h,
                        0.10,
                        Vec3::new(span + 0.24, 0.20, 0.22),
                        sill,
                    );
                }
                place(
                    batch,
                    0.0,
                    full_h - 0.06,
                    0.14,
                    Vec3::new(span + 0.34, 0.26, 0.30),
                    frame_dark,
                );
            }
        }
        place(
            batch,
            0.0,
            0.34,
            0.05,
            Vec3::new(span + 0.12, 0.68, 0.12),
            frame_dark,
        );
        let pitch = match grammar {
            FacadeGrammar::Industrial => 2.40,
            _ if use_kind == ParcelUse::Commercial => 2.25,
            _ => 2.45,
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
                // Masonry stallriser kickplate + sloped projecting stone sill ledge (+5.5 cm) + dark drip +
                // deep `0.20 m` recessed `FacadeGlass` storefront bay + shadowed fascia soffit.
                place_pbr(
                    batch,
                    0.0,
                    0.22,
                    0.12,
                    Vec3::new(bay_w + 0.28, 0.44, 0.24),
                    color([0.48, 0.49, 0.50], 1.0),
                    Surface::TowerDressedStone,
                );
                // Projecting sloped stallriser stone coping ledge + dark under-sill shadow drip.
                place_pbr(
                    batch,
                    0.0,
                    0.46,
                    sill_total_d * 0.5,
                    Vec3::new(bay_w + 0.34, 0.07, sill_total_d),
                    mul_tint(sill, 1.04),
                    Surface::TowerDressedStone,
                );
                place(
                    batch,
                    0.0,
                    0.415,
                    (reveal_outer + 0.025) * 0.5,
                    Vec3::new(bay_w + 0.30, 0.032, reveal_outer + 0.025),
                    drip_shadow,
                );
                // Left/right stone reveal piers + recessed dark inner cheeks framing the 20 cm storefront pocket.
                for sx in [-1.0_f32, 1.0] {
                    place_pbr(
                        batch,
                        sx * (bay_w * 0.5 + 0.11),
                        1.46,
                        0.12,
                        Vec3::new(0.22, 2.24, 0.24),
                        sill,
                        Surface::TowerDressedStone,
                    );
                    place(
                        batch,
                        sx * (bay_w * 0.5 - 0.015),
                        1.46,
                        0.11,
                        Vec3::new(0.04, 2.16, 0.21),
                        cheek_shadow,
                    );
                }
                // Deep dark top soffit overhang under storefront cornice.
                place(
                    batch,
                    0.0,
                    2.47,
                    0.125,
                    Vec3::new(bay_w + 0.06, 0.075, 0.23),
                    soffit_shadow,
                );
                place_glass(
                    batch,
                    0.0,
                    1.20,
                    FACADE_WINDOW_GLASS_OFFSET_M,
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
                    FACADE_WINDOW_GLASS_OFFSET_M,
                    bay_w,
                    0.44,
                    if is_front { shop_transom } else { shop_glass },
                );
                place(
                    batch,
                    0.0,
                    1.96,
                    0.075,
                    Vec3::new(bay_w + 0.08, 0.10, 0.15),
                    frame_dark,
                );
                place(
                    batch,
                    0.0,
                    2.72,
                    0.17,
                    Vec3::new(bay_w + 0.44, 0.36, 0.34),
                    frame_dark,
                );
                place(
                    batch,
                    0.0,
                    2.72,
                    0.22,
                    Vec3::new(bay_w + 0.12, 0.24, 0.24),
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
                    let stoop_h = 0.16 + stoop_skirt;
                    place_pbr(
                        batch,
                        0.0,
                        0.16 - stoop_h * 0.5,
                        0.58,
                        Vec3::new(1.85, stoop_h, 1.12),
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
                    let stoop_h = 0.24 + stoop_skirt;
                    place_pbr(
                        batch,
                        lx,
                        0.24 - stoop_h * 0.5,
                        0.56,
                        Vec3::new(dw + 0.9, stoop_h, 1.05),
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
                let max_ww = ((span * 0.5 - lx.abs() - 0.24) * 2.0).max(0.76);
                let (ww_raw, wh) = match grammar {
                    FacadeGrammar::Modernist => {
                        let m_span = (span - 0.72).max(1.2);
                        let m_bay = m_span / cols as f32;
                        (
                            (m_bay - 0.14).clamp(1.30, 2.45),
                            (storey_h * 0.48).clamp(1.24, 1.54),
                        )
                    }
                    FacadeGrammar::Industrial => (1.52_f32.min(span - 0.9), 1.72),
                    FacadeGrammar::ArtDeco => (1.36, (storey_h * 0.58).clamp(1.48, 1.82)),
                    FacadeGrammar::TimberCraft => (1.32, 1.44),
                    FacadeGrammar::HistoricClassical => match use_kind {
                        ParcelUse::Civic => (1.55, 1.88),
                        ParcelUse::Commercial => (1.44, 1.66),
                        _ => (1.36, 1.56),
                    },
                };
                let ww = ww_raw.min(max_ww);
                let wy = fy + storey_h * 0.53;
                let ghw = ww * 0.5;
                let ghh = wh * 0.5;
                // True `0.20 m` recessed window reveal embrasure (`FACADE_WINDOW_REVEAL_DEPTH_M`):
                // glazing sits deep at `lz = +0.020 m` inside `0.220 m` projecting dressed stone/masonry
                // jamb reveals, dark-shadowed inner cheeks, deep top soffit overhang, sloped projecting
                // stone sill (`+5.5 cm` past jambs with dark under-sill shadow drip), and recessed sash.
                let reveal_depth = reveal_outer;
                let jamb_w = 0.12_f32.min(((max_ww - ww) * 0.5).max(0.08));
                let jamb_surf = match grammar {
                    FacadeGrammar::Industrial | FacadeGrammar::ArtDeco => {
                        Surface::TowerDressedStone
                    }
                    _ => Surface::ResidentialLimestone,
                };
                for sx in [-1.0_f32, 1.0] {
                    place_pbr(
                        batch,
                        lx + sx * (ghw + jamb_w * 0.5),
                        wy,
                        reveal_depth * 0.5,
                        Vec3::new(jamb_w, wh + 0.08, reveal_depth),
                        mul_tint(sill, 0.90),
                        jamb_surf,
                    );
                    // Dark-shadowed recessed inner reveal cheek tapering back to the glass plane.
                    place(
                        batch,
                        lx + sx * (ghw - 0.018),
                        wy,
                        (FACADE_WINDOW_GLASS_OFFSET_M + reveal_depth - 0.005) * 0.5,
                        Vec3::new(0.046, wh, reveal_depth - FACADE_WINDOW_GLASS_OFFSET_M),
                        cheek_shadow,
                    );
                }
                // Dark-shadowed top soffit lintel cavity + subtle inner pelmet shadow lip casting a
                // crisp recessed overhang shadow even under diffuse daylight.
                place(
                    batch,
                    lx,
                    wy + ghh - 0.018,
                    (FACADE_WINDOW_GLASS_OFFSET_M + reveal_depth) * 0.5,
                    Vec3::new(
                        ww + 0.04,
                        0.068,
                        reveal_depth - FACADE_WINDOW_GLASS_OFFSET_M,
                    ),
                    soffit_shadow,
                );
                place(
                    batch,
                    lx,
                    wy + ghh - 0.062,
                    FACADE_WINDOW_GLASS_OFFSET_M + 0.026,
                    Vec3::new(ww - 0.04, 0.036, 0.048),
                    mul_tint(soffit_shadow, 0.85),
                );
                // Recessed inner bottom sash apron closing the `20 cm` embrasure base.
                place(
                    batch,
                    lx,
                    wy - ghh + 0.016,
                    (FACADE_WINDOW_GLASS_OFFSET_M + reveal_depth - 0.006) * 0.5,
                    Vec3::new(
                        ww + 0.04,
                        0.044,
                        reveal_depth - FACADE_WINDOW_GLASS_OFFSET_M,
                    ),
                    cheek_shadow,
                );
                let wi = ((style_hash as usize)
                    .wrapping_add(side * 13)
                    .wrapping_add(st as usize * 31)
                    .wrapping_add(c as usize * 7))
                    % win_palette.len();
                let pane_top = win_palette[wi];
                let pane_bot = mul_tint(pane_top, 0.72);
                let gp = |x: f32, y: f32| {
                    center
                        + frot
                            * Vec3::new(
                                lx + x,
                                base_y + wy + y,
                                depth_off + FACADE_WINDOW_GLASS_OFFSET_M,
                            )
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
                // Helper closure emitting a projecting weathered sloped stone sill (`+5.5 cm` past
                // jamb face) with an ~8 deg outward wash bevel and crisp dark under-sill shadow drip.
                let place_sloped_sill =
                    |batch: &mut Batch,
                     sill_w: f32,
                     sill_h: f32,
                     sill_tint: Tint,
                     sill_surf: Surface| {
                        let sy = wy - ghh - sill_h * 0.5 - 0.004;
                        place_pbr(
                            batch,
                            lx,
                            sy,
                            sill_total_d * 0.5,
                            Vec3::new(sill_w, sill_h, sill_total_d),
                            sill_tint,
                            sill_surf,
                        );
                        // Outward-sloped weathered stone wash cap catching grazing daylight.
                        let slope_rot = frot * Quat::from_rotation_x(0.14);
                        draw_box_projected(
                            batch,
                            center
                                + frot
                                    * Vec3::new(
                                        lx,
                                        base_y + sy + sill_h * 0.44,
                                        depth_off + sill_total_d * 0.53,
                                    ),
                            slope_rot,
                            Vec3::new(sill_w - 0.02, 0.032, sill_total_d * 0.94),
                            mul_tint(sill_tint, 1.07),
                            sill_surf,
                        );
                        // Crisp dark under-sill shadow drip groove / corbel undercut directly beneath nose.
                        place(
                            batch,
                            lx,
                            sy - sill_h * 0.5 - 0.017,
                            (reveal_depth + 0.026) * 0.5,
                            Vec3::new(sill_w - 0.06, 0.036, reveal_depth + 0.026),
                            drip_shadow,
                        );
                    };
                match grammar {
                    FacadeGrammar::Modernist => {
                        // Deep cantilevered sun-hood lintel + projecting sloped sill with dark drip.
                        let rib_w = (ww + 0.24).min(max_ww + 0.18);
                        place_sloped_sill(
                            batch,
                            rib_w,
                            0.11,
                            mul_tint(sill, 0.92),
                            Surface::Concrete,
                        );
                        place_pbr(
                            batch,
                            lx,
                            wy + ghh + 0.125,
                            0.15,
                            Vec3::new(rib_w, 0.23, 0.30),
                            frame_dark,
                            Surface::Concrete,
                        );
                        place(
                            batch,
                            lx,
                            wy + wh * 0.16,
                            0.044,
                            Vec3::new(ww - 0.04, 0.040, 0.040),
                            mullion,
                        );
                        place(batch, lx, wy, 0.044, Vec3::new(0.046, wh, 0.042), mullion);
                    }
                    FacadeGrammar::Industrial => {
                        // Deep-set steel-sash 3x3 factory grid muntins + soldier-course lintel & sloped sill.
                        for f in [-0.17_f32, 0.17] {
                            place(
                                batch,
                                lx + ww * f,
                                wy,
                                0.044,
                                Vec3::new(0.040, wh, 0.038),
                                mullion,
                            );
                            place(
                                batch,
                                lx,
                                wy + wh * f,
                                0.044,
                                Vec3::new(ww, 0.040, 0.038),
                                mullion,
                            );
                        }
                        place_sloped_sill(batch, ww + 0.30, 0.13, sill, Surface::TowerDressedStone);
                        place_pbr(
                            batch,
                            lx,
                            wy + ghh + 0.14,
                            0.145,
                            Vec3::new(ww + 0.34, 0.27, 0.29),
                            color([0.48, 0.48, 0.46], 1.0),
                            Surface::TowerDressedStone,
                        );
                    }
                    FacadeGrammar::ArtDeco => {
                        // Dark recessed spandrel tying vertical windows + fluted piers, header & sloped stone sill.
                        if st >= 1 && st + 1 < storeys {
                            place(
                                batch,
                                lx,
                                fy + storey_h,
                                0.065,
                                Vec3::new(ww + 0.04, (storey_h - wh).max(0.25), 0.11),
                                spandrel,
                            );
                        }
                        for ps in [-ghw - 0.18, ghw + 0.18] {
                            place_pbr(
                                batch,
                                lx + ps,
                                wy,
                                0.12,
                                Vec3::new(0.22, storey_h, 0.24),
                                sill,
                                Surface::ResidentialLimestone,
                            );
                        }
                        place_sloped_sill(
                            batch,
                            ww + 0.30,
                            0.13,
                            sill,
                            Surface::ResidentialLimestone,
                        );
                        place_pbr(
                            batch,
                            lx,
                            wy + ghh + 0.14,
                            0.145,
                            Vec3::new(ww + 0.34, 0.28, 0.29),
                            sill,
                            Surface::ResidentialLimestone,
                        );
                        place(
                            batch,
                            lx,
                            wy + wh * 0.14,
                            0.044,
                            Vec3::new(ww - 0.04, 0.044, 0.040),
                            mullion,
                        );
                        place(batch, lx, wy, 0.044, Vec3::new(0.048, wh, 0.042), mullion);
                    }
                    FacadeGrammar::TimberCraft => {
                        place(
                            batch,
                            lx,
                            wy + wh * 0.12,
                            0.044,
                            Vec3::new(ww, 0.052, 0.040),
                            mullion,
                        );
                        place(batch, lx, wy, 0.044, Vec3::new(0.050, wh, 0.040), mullion);
                        if genre == ArchitecturalGenre::MachiyaTimber && st == 0 {
                            for ki in -2..=2 {
                                place(
                                    batch,
                                    lx + ki as f32 * (ww * 0.18),
                                    wy,
                                    0.078,
                                    Vec3::new(0.036, wh, 0.040),
                                    frame_dark,
                                );
                            }
                        }
                        place_sloped_sill(
                            batch,
                            ww + 0.32,
                            0.12,
                            sill,
                            Surface::ResidentialLimestone,
                        );
                        place_pbr(
                            batch,
                            lx,
                            wy + ghh + 0.13,
                            0.145,
                            Vec3::new(ww + 0.36, 0.25, 0.29),
                            sill,
                            Surface::ResidentialLimestone,
                        );
                    }
                    FacadeGrammar::HistoricClassical => {
                        place(
                            batch,
                            lx,
                            wy + wh * 0.10,
                            0.044,
                            Vec3::new(ww, 0.054, 0.040),
                            mullion,
                        );
                        place(batch, lx, wy, 0.044, Vec3::new(0.052, wh, 0.040), mullion);
                        // Deep projecting moulded sloped stone sill + `0.30 m` pedimental lintel hood & keystone.
                        place_sloped_sill(
                            batch,
                            ww + 0.36,
                            0.14,
                            sill,
                            Surface::ResidentialLimestone,
                        );
                        place_pbr(
                            batch,
                            lx,
                            wy + ghh + 0.145,
                            0.155,
                            Vec3::new(ww + 0.40, 0.28, 0.31),
                            sill,
                            Surface::ResidentialLimestone,
                        );
                        // Stepped cornice cap moulding & central keystone crowning the architrave header.
                        place_pbr(
                            batch,
                            lx,
                            wy + ghh + 0.305,
                            0.175,
                            Vec3::new(ww + 0.48, 0.075, 0.35),
                            mul_tint(sill, 1.05),
                            Surface::ResidentialLimestone,
                        );
                        place_pbr(
                            batch,
                            lx,
                            wy + ghh + 0.155,
                            0.185,
                            Vec3::new(0.24, 0.34, 0.34),
                            mul_tint(sill, 1.06),
                            Surface::ResidentialLimestone,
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
    skirt_drop: f32,
    trim_tint: Tint,
) {
    let rail = color([0.16, 0.18, 0.21], 1.0);
    // Landing + 3 stepped limestone treads projecting gently outward toward `-Z`,
    // each skirted solidly down to `min_corner_ground_y - 0.35 m` so slopes leave zero gap.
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
        let total_h = h + skirt_drop;
        draw_box_projected(
            batch,
            center + rot * Vec3::new(0.0, base_y + h - total_h * 0.5, front_z + dz),
            rot,
            Vec3::new(w, total_h, depth),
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
    stoop_skirt: f32,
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
        sinks.stoop_skirt,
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
    include_plinth: bool,
) -> f32 {
    if include_plinth {
        draw_box_projected(
            sinks.batch,
            center + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
            rot,
            Vec3::new(hw * 2.0 + 0.10, plinth_h, hd * 2.0 + 0.10),
            plinth_tint,
            Surface::TowerDressedStone,
        );
    }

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
    let shaft_y0 = pod_y + pod_cornice_h * 0.65 - 0.02;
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
        let crown_y0 = shaft_y + crown_cornice_h - 0.02;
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

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_non_grid_buildings(
    geom: &mut ChunkGeometry,
    pieces: &mut Vec<super::chunk::BuiltPiece>,
    world: &Sandbox,
    region: &RegionalWorld,
    coord: ChunkCoord,
    lod: Lod,
    pinned_legacy: Option<Point>,
    kit: &super::Kit,
    has_live: bool,
) {
    let origin = coord.origin();
    let ox = f64::from(origin.x);
    let oz = f64::from(origin.y);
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
        let (min_ty, max_ty) = if geom.relief.is_some() {
            non_grid_obb_terrain_minmax(world, &b)
        } else {
            (0.0, 0.0)
        };
        // Anchor exterior wall datum `wall_y0 = base_y + 0.24` identically to `non_grid_floor_y`
        // (`max_obb_terrain_y + 0.24`), extending the stone plinth skirt down below `min_ty` so
        // uphill slopes never pierce interiors and downhill corners never hover.
        let base_y = if geom.relief.is_some() { max_ty } else { 0.032 };
        let relief_skirt = if geom.relief.is_some() {
            ((max_ty - min_ty) + 0.90).clamp(0.90, 6.0)
        } else {
            0.0
        };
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
        let storey_h = non_grid_storey_height(&b);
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

        // Plinths, stoops, rear garden patios, and ground hedges stay permanently merged in
        // `geom.foundation` so hiding `NonGridShellPiece(b.id)` preserves grounded site aprons.
        let pad_skirt = if geom.relief.is_some() {
            ((max_ty - min_ty).max(0.0) + 0.45).clamp(0.45, 6.0)
        } else {
            0.0
        };
        let sample_local_ground = |lx: f32, lz: f32| -> f32 {
            if let Some(surface) = geom.relief.as_deref() {
                let span = worldgen::CHUNK_SIZE as f32;
                let w = center + rot * Vec3::new(lx, 0.0, lz);
                if (0.0..=span).contains(&w.x) && (0.0..=span).contains(&w.z) {
                    return terrain_surface_y(surface, w.x, w.z);
                }
                return terrain_y(world, origin, w.x, w.z);
            }
            0.0
        };
        match b.typology {
            NonGridTypology::SteppedPodiumTower if storeys >= 4 && hw >= 4.4 && hd >= 4.2 => {
                draw_box_projected(
                    &mut geom.foundation,
                    center + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                    rot,
                    Vec3::new(hw * 2.0 + 0.10, plinth_h, hd * 2.0 + 0.10),
                    plinth_tint,
                    Surface::TowerDressedStone,
                );
            }
            NonGridTypology::CornerAnchor => {
                draw_box_projected(
                    &mut geom.foundation,
                    center + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                    rot,
                    Vec3::new(hw * 2.0 + 0.10, plinth_h, hd * 2.0 + 0.10),
                    plinth_tint,
                    Surface::TowerDressedStone,
                );
            }
            NonGridTypology::PerimeterL if front_side == 3 && hw >= 4.6 && hd >= 4.2 => {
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
                        &mut geom.foundation,
                        wc + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                        rot,
                        Vec3::new(whw * 2.0 + 0.08, plinth_h, whd * 2.0 + 0.08),
                        plinth_tint,
                        Surface::TowerDressedStone,
                    );
                }
                let nook_hw = (hw - wing_hw).max(1.2);
                let nook_hd = (hd - bar_hd).max(1.2);
                let nook_top_y = base_y + 0.04;
                let nook_h = 0.04 + pad_skirt;
                let nook_c = to_world(-wing_side * (hw - nook_hw), nook_top_y, hd - nook_hd);
                draw_box_projected(
                    &mut geom.foundation,
                    to_world(
                        -wing_side * (hw - nook_hw),
                        nook_top_y - nook_h * 0.5,
                        hd - nook_hd,
                    ),
                    rot,
                    Vec3::new(nook_hw * 1.90, nook_h, nook_hd * 1.90),
                    patio_tint,
                    Surface::CornerClaySetts,
                );
                draw_box_projected(
                    &mut geom.foundation,
                    nook_c + Vec3::Y * 0.015,
                    rot,
                    Vec3::new(nook_hw * 1.38, 0.03, nook_hd * 1.38),
                    court_lawn,
                    Surface::CutTurf,
                );
                super::site_frontage::emit_layered_shrub(
                    &mut geom.foundation,
                    nook_c + rot * Vec3::new(nook_hw * 0.35, 0.03, -nook_hd * 0.30),
                    0.56,
                );
                if nook_hw >= 2.2 && nook_hd >= 2.0 {
                    emit_courtyard_tree(
                        &mut geom.decor,
                        nook_c + Vec3::Y * 0.04,
                        rot,
                        0.62,
                        kit,
                        lod,
                    );
                }
            }
            NonGridTypology::PerimeterU if front_side == 3 && hw >= 5.8 && hd >= 4.4 => {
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
                        &mut geom.foundation,
                        wc + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                        rot,
                        Vec3::new(whw * 2.0 + 0.08, plinth_h, whd * 2.0 + 0.08),
                        plinth_tint,
                        Surface::TowerDressedStone,
                    );
                }
                let inner_hw = (hw - wing_hw * 2.0).max(1.4);
                let inner_hd = (hd - bar_hd).max(1.4);
                let court_top_y = base_y + 0.04;
                let court_h = 0.04 + pad_skirt;
                let court_c = to_world(0.0, court_top_y, hd - inner_hd);
                draw_box_projected(
                    &mut geom.foundation,
                    to_world(0.0, court_top_y - court_h * 0.5, hd - inner_hd),
                    rot,
                    Vec3::new(inner_hw * 1.94, court_h, inner_hd * 1.92),
                    patio_tint,
                    Surface::CornerClaySetts,
                );
                draw_box_projected(
                    &mut geom.foundation,
                    court_c + Vec3::Y * 0.015,
                    rot,
                    Vec3::new(inner_hw * 1.48, 0.03, inner_hd * 1.44),
                    court_lawn,
                    Surface::CutTurf,
                );
                for sx in [-inner_hw * 0.48, inner_hw * 0.48] {
                    super::site_frontage::emit_layered_shrub(
                        &mut geom.foundation,
                        court_c + rot * Vec3::new(sx, 0.03, inner_hd * 0.42),
                        0.50,
                    );
                }
                emit_courtyard_tree(
                    &mut geom.decor,
                    court_c + Vec3::Y * 0.04,
                    rot,
                    0.66,
                    kit,
                    lod,
                );
            }
            NonGridTypology::RowhouseBay => {
                let main_hd = hd * 0.78;
                let main_c = if front_side == 3 {
                    to_world(0.0, 0.0, -hd + main_hd)
                } else {
                    center
                };
                draw_box_projected(
                    &mut geom.foundation,
                    main_c + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                    rot,
                    Vec3::new(hw * 2.0 + 0.04, plinth_h, main_hd * 2.0 + 0.06),
                    plinth_tint,
                    Surface::TowerDressedStone,
                );
                draw_box_projected(
                    &mut geom.foundation,
                    main_c + Vec3::Y * (wall_y0 + 0.12),
                    rot,
                    Vec3::new(hw * 2.0 + 0.06, 0.34, main_hd * 2.0 + 0.06),
                    color([0.66, 0.64, 0.60], 1.0),
                    Surface::TowerDressedStone,
                );
                if front_side == 3 {
                    emit_front_stoop(
                        &mut geom.foundation,
                        center,
                        rot,
                        -hd,
                        base_y,
                        pad_skirt,
                        trim_tint,
                    );
                }
            }
            NonGridTypology::CivicHall => {
                draw_box_projected(
                    &mut geom.foundation,
                    center + Vec3::Y * (base_y + 0.24 - relief_skirt * 0.5),
                    rot,
                    Vec3::new(hw * 2.0 + 0.28, plinth_h + 0.24, hd * 2.0 + 0.28),
                    trim_tint,
                    Surface::TowerDressedStone,
                );
            }
            NonGridTypology::DetachedLCottage if hw >= 3.8 && hd >= 3.4 => {
                let main_hd = hd * 0.64;
                let main_c = to_world(0.0, 0.0, -hd * 0.12);
                draw_box_projected(
                    &mut geom.foundation,
                    main_c + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                    rot,
                    Vec3::new(hw * 2.0 + 0.12, plinth_h, main_hd * 2.0 + 0.12),
                    plinth_tint,
                    Surface::TowerDressedStone,
                );
                if front_side == 3 {
                    let pz = -hd * 0.12 - main_hd - 0.85;
                    let pw = (hw * 0.96).min(3.8);
                    let porch_min_y = if geom.relief.is_some() {
                        [
                            sample_local_ground(-pw * 0.5, pz - 0.82),
                            sample_local_ground(pw * 0.5, pz - 0.82),
                            sample_local_ground(-pw * 0.5, pz + 0.82),
                            sample_local_ground(pw * 0.5, pz + 0.82),
                        ]
                        .into_iter()
                        .fold(min_ty, f32::min)
                    } else {
                        base_y
                    };
                    // Timber porch deck + solid masonry foundation skirt down to `min_corner_ground_y - 0.38 m`.
                    draw_box_projected(
                        &mut geom.foundation,
                        to_world(0.0, base_y + 0.25, pz),
                        rot,
                        Vec3::new(pw, 0.14, 1.65),
                        color([0.74, 0.68, 0.60], 1.0),
                        Surface::DoorTimber,
                    );
                    let skirt_top = base_y + 0.18;
                    let skirt_bot = (porch_min_y - 0.38).min(base_y - 0.10);
                    let skirt_h = (skirt_top - skirt_bot).max(0.24);
                    draw_box_projected(
                        &mut geom.foundation,
                        to_world(0.0, skirt_top - skirt_h * 0.5, pz),
                        rot,
                        Vec3::new(pw - 0.06, skirt_h, 1.59),
                        plinth_tint,
                        Surface::TowerDressedStone,
                    );
                    let hedge = color([0.22, 0.39, 0.20], 1.0);
                    for hs in [-1.0_f32, 1.0] {
                        let hx = hs * (hw * 0.56 + 0.55);
                        let hz = -hd - 2.1;
                        let hy = if geom.relief.is_some() {
                            sample_local_ground(hx, hz)
                        } else {
                            base_y
                        };
                        geom.foundation.surface_oriented_box(
                            to_world(hx, hy + 0.34, hz),
                            Vec3::new((hw * 0.78).max(1.2), 0.78, 0.58),
                            rot,
                            hedge,
                            Surface::Grass,
                        );
                    }
                }
                let side = if (h >> 18).is_multiple_of(2) {
                    -1.0_f32
                } else {
                    1.0
                };
                let tree_p = to_world(-side * (hw * 0.46), base_y + 0.04, hd * 0.54);
                emit_courtyard_tree(&mut geom.decor, tree_p, rot, 0.70, kit, lod);
            }
            _ if storeys >= 5 && hw >= 4.4 && hd >= 4.2 => {
                draw_box_projected(
                    &mut geom.foundation,
                    center + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                    rot,
                    Vec3::new(hw * 2.0 + 0.10, plinth_h, hd * 2.0 + 0.10),
                    plinth_tint,
                    Surface::TowerDressedStone,
                );
            }
            _ => {
                draw_box_projected(
                    &mut geom.foundation,
                    center + Vec3::Y * (base_y + 0.14 - relief_skirt * 0.5),
                    rot,
                    Vec3::new(hw * 2.0 + 0.08, plinth_h, hd * 2.0 + 0.08),
                    plinth_tint,
                    Surface::TowerDressedStone,
                );
            }
        }

        // For `Lod::Near` (~4-12 buildings around the player), OR `Lod::Mid`/`Lod::Far` chunks
        // strictly inside the SE ISO foreground corridor (`dx, dz in -1..=3`) while the player is
        // inside an active building (`pinned_legacy`, `active_building_plan`, or
        // `active_non_grid_building`), isolate the above-plinth exterior shell into
        // `BuiltPiece::NonGridShell` for instant `0.002 ms` visibility toggle and ray-cutaway
        // occlusion. Outdoor `Lod::Mid` and `Lod::Far` chunks stay 100% merged in `geom.foundation`
        // (`0` extra entities).
        let isolate_shell = lod == Lod::Near
            || ((pinned_legacy.is_some()
                || world.active_building_plan().is_some()
                || world.active_non_grid_building().is_some())
                && {
                    let pc = player.chunk();
                    let dcx = coord.x - pc.x;
                    let dcz = coord.y - pc.y;
                    (-1..=3).contains(&dcx) && (-1..=3).contains(&dcz)
                });
        let mut shell_batch = isolate_shell.then(Batch::default);
        let mut shell_bulbs = isolate_shell.then(Batch::default);
        let mut shell_imports: Vec<ImportedFixture> = Vec::new();
        let mut snow_top_y = base_y + 0.18 + storeys as f32 * storey_h + 0.22;
        let mut snow_cap_center = center;
        let mut snow_cap_hw = hw;
        let mut snow_cap_hd = hd;
        let mut snow_cap_flat = matches!(
            b.identity.genre.roof_grammar(),
            RoofGrammar::FlatCantilever
                | RoofGrammar::SteppedDeco
                | RoofGrammar::MinimalMonolith
                | RoofGrammar::GreenTerrace
        );
        {
            let mut sinks =
                if let (Some(sb), Some(sbulbs)) = (shell_batch.as_mut(), shell_bulbs.as_mut()) {
                    NgSinks {
                        batch: sb,
                        bulbs: sbulbs,
                        imports: &mut shell_imports,
                        use_glb_hvac: geom.habitat_trees && lod != Lod::Far,
                        genre: b.identity.genre,
                        stoop_skirt: pad_skirt,
                    }
                } else {
                    NgSinks {
                        batch: &mut geom.foundation,
                        bulbs: &mut geom.lamp_bulbs,
                        imports: &mut geom.outdoor_imports,
                        use_glb_hvac: geom.habitat_trees && lod != Lod::Far,
                        genre: b.identity.genre,
                        stoop_skirt: pad_skirt,
                    }
                };
            match b.typology {
                NonGridTypology::SteppedPodiumTower if storeys >= 4 && hw >= 4.4 && hd >= 4.2 => {
                    let hr = worldgen::HighRiseMassingProfile::for_footprint(
                        b.id,
                        b.storeys,
                        hw * 2.0,
                        hd * 2.0,
                        h,
                    );
                    let setback = hr.cornice_setback_m.clamp(0.60, 2.10);
                    let tw = (hw - setback)
                        .clamp(hw * 0.62, (hw - 0.50).max(2.6))
                        .max(3.0);
                    let td = (hd - setback)
                        .clamp(hd * 0.62, (hd - 0.50).max(2.4))
                        .max(2.8);
                    let (top_hw, top_hd) = if hr.crown_storeys > 0 && tw >= 3.6 && td >= 3.2 {
                        let cs = (setback * 0.65).clamp(0.55, 1.45);
                        (
                            (tw - cs).clamp(tw * 0.56, tw - 0.45).max(2.4),
                            (td - cs).clamp(td * 0.56, td - 0.45).max(2.2),
                        )
                    } else {
                        (tw, td)
                    };
                    snow_cap_hw = top_hw;
                    snow_cap_hd = top_hd;
                    snow_cap_flat = true;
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
                        false,
                    ) + 0.12;
                }
                NonGridTypology::CornerAnchor => {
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
                    let bar_hd = hd * 0.56;
                    let bar_c = to_world(0.0, 0.0, -hd + bar_hd);
                    snow_cap_center = bar_c;
                    snow_cap_hd = bar_hd;
                    let wing_side = if (h >> 17).is_multiple_of(2) {
                        -1.0_f32
                    } else {
                        1.0
                    };
                    let wing_hw = hw * 0.45;
                    let wing_hd = hd - bar_hd + 0.15;
                    let wing_c = to_world(wing_side * (hw - wing_hw), 0.0, hd - wing_hd);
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
                }
                NonGridTypology::PerimeterU if front_side == 3 && hw >= 5.8 && hd >= 4.4 => {
                    let bar_hd = hd * 0.48;
                    let bar_c = to_world(0.0, 0.0, -hd + bar_hd);
                    snow_cap_center = bar_c;
                    snow_cap_hd = bar_hd;
                    let wing_hw = hw * 0.31;
                    let wing_hd = hd - bar_hd + 0.15;
                    let left_c = to_world(-hw + wing_hw, 0.0, hd - wing_hd);
                    let right_c = to_world(hw - wing_hw, 0.0, hd - wing_hd);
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
                }
                NonGridTypology::RowhouseBay => {
                    let main_hd = hd * 0.78;
                    let main_c = if front_side == 3 {
                        to_world(0.0, 0.0, -hd + main_hd)
                    } else {
                        center
                    };
                    snow_cap_center = main_c;
                    snow_cap_hd = main_hd;
                    snow_cap_flat = (h >> 20) % 3 == 2;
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
                    if front_side == 3 {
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
                    snow_cap_flat = false;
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
                    snow_cap_flat = false;
                    let main_hd = hd * 0.64;
                    let main_c = to_world(0.0, 0.0, -hd * 0.12);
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
                    if front_side == 3 {
                        let pz = -hd * 0.12 - main_hd - 0.85;
                        let pw = (hw * 0.96).min(3.8);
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
                    }
                }
                _ if storeys >= 5 && hw >= 4.4 && hd >= 4.2 => {
                    let hr = worldgen::HighRiseMassingProfile::for_footprint(
                        b.id,
                        b.storeys,
                        hw * 2.0,
                        hd * 2.0,
                        h,
                    );
                    let setback = hr.cornice_setback_m.clamp(0.60, 2.10);
                    let tw = (hw - setback)
                        .clamp(hw * 0.62, (hw - 0.50).max(2.6))
                        .max(3.0);
                    let td = (hd - setback)
                        .clamp(hd * 0.62, (hd - 0.50).max(2.4))
                        .max(2.8);
                    let (top_hw, top_hd) = if hr.crown_storeys > 0 && tw >= 3.6 && td >= 3.2 {
                        let cs = (setback * 0.65).clamp(0.55, 1.45);
                        (
                            (tw - cs).clamp(tw * 0.56, tw - 0.45).max(2.4),
                            (td - cs).clamp(td * 0.56, td - 0.45).max(2.2),
                        )
                    } else {
                        (tw, td)
                    };
                    snow_cap_hw = top_hw;
                    snow_cap_hd = top_hd;
                    snow_cap_flat = true;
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
                        false,
                    ) + 0.12;
                }
                _ => {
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
        }
        let edges_here = region.non_grid_road_edges_arc_in_chunk(coord);
        let snow_here = evaluate_active_winter_snow(world, 24.0, b.id);
        emit_building_frontage_walk(
            &mut geom.foundation,
            world,
            origin,
            geom.relief.as_deref(),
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
        );
        if snow_here.active {
            let snow_tint = color([0.94, 0.96, 0.99], 1.0);
            if snow_cap_flat {
                let cap_h = snow_here.roof_snow_cap_thickness_m.clamp(0.10, 0.30);
                draw_box_projected(
                    shell_batch.as_mut().unwrap_or(&mut geom.foundation),
                    snow_cap_center + Vec3::Y * (snow_top_y + cap_h * 0.5),
                    rot,
                    Vec3::new(snow_cap_hw * 1.84, cap_h, snow_cap_hd * 1.84),
                    snow_tint,
                    Surface::UpperLimewash,
                );
            }
            // Subdivide windward eave drift into terrain-grounded tiles so sloped yards never hover (`D1`).
            let drift_h = snow_here.windward_eave_drift_height_m.clamp(0.18, 0.54);
            let drift_l = snow_here.windward_eave_drift_length_m.clamp(0.65, 1.35);
            let drift_z = hd + drift_l * 0.42;
            let segs = ((hw * 2.0) / 2.2).ceil().clamp(1.0, 6.0) as usize;
            let seg_w = (hw * 1.92) / segs as f32;
            for si in 0..segs {
                let lx = -hw * 0.96 + (si as f32 + 0.5) * seg_w;
                let (d_min, d_max) = if geom.relief.is_some() {
                    let mut lo = f32::INFINITY;
                    let mut hi = f32::NEG_INFINITY;
                    for (ox_s, oz_s) in [
                        (0.0, 0.0),
                        (-seg_w * 0.5, -drift_l * 0.48),
                        (seg_w * 0.5, -drift_l * 0.48),
                        (-seg_w * 0.5, drift_l * 0.48),
                        (seg_w * 0.5, drift_l * 0.48),
                    ] {
                        let ty = sample_local_ground(lx + ox_s, drift_z + oz_s);
                        lo = lo.min(ty);
                        hi = hi.max(ty);
                    }
                    (lo, hi)
                } else {
                    (base_y, base_y)
                };
                let d_top = d_max + drift_h * 0.75;
                let d_bot = d_min - 0.35;
                let d_thick = (d_top - d_bot).clamp(drift_h, 3.2);
                draw_box_projected(
                    &mut geom.foundation,
                    center + rot * Vec3::new(lx, d_top - d_thick * 0.5, drift_z),
                    rot,
                    Vec3::new(seg_w + 0.04, d_thick, drift_l),
                    snow_tint,
                    Surface::UpperLimewash,
                );
            }
        }
        if let (Some(mut sb), Some(mut sbulbs)) = (shell_batch, shell_bulbs) {
            sb.imported_fittings.append(&mut shell_imports);
            if sb.has_any_content() {
                sb.prebuild(has_live, origin);
                if sbulbs.has_geometry() {
                    sbulbs.prebuild(false, origin);
                }
                pieces.push(super::chunk::BuiltPiece::NonGridShell {
                    building_id: b.id,
                    batch: Box::new(sb),
                    lamp_bulbs: Box::new(sbulbs),
                });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_building_frontage_walk(
    batch: &mut Batch,
    world: &Sandbox,
    origin: Point,
    relief: Option<&worldgen::regional::TerrainSurface>,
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
) {
    let sidewalk_datum = worldgen::regional::nav_topology::NON_GRID_SIDEWALK_SURFACE_OFFSET_M;
    let apron = color([0.74, 0.72, 0.67], 1.0);
    let joint_seam = color([0.26, 0.25, 0.23], 0.95);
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
    let sample_ground_y = |lx: f32, lz: f32| -> f32 {
        if let Some(surface) = relief {
            let span = worldgen::CHUNK_SIZE as f32;
            if (0.0..=span).contains(&lx) && (0.0..=span).contains(&lz) {
                return terrain_surface_y(surface, lx, lz);
            }
            return terrain_y(world, origin, lx, lz);
        }
        0.0
    };
    let raycast_curb_distance = |start_local: Vec3| -> Option<f32> {
        let swx = ox + f64::from(start_local.x);
        let swz = oz + f64::from(start_local.z);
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
                if t > 0.15 && t <= 8.5 && (-0.05..=1.05).contains(&u) {
                    let d_curb = (t - ehw).max(0.8);
                    if d_curb < best_d {
                        best_d = d_curb;
                    }
                }
            }
        }
        best_d.is_finite().then_some(best_d as f32)
    };
    if is_streetwall {
        // Raycast full-width sidewalk seam apron straight to curved street curbs (clamped
        // `1.20..=4.50 m`) and subdivide into terrain-graded strips so slopes never leave ledges.
        let start_local = center + frot * Vec3::new(0.0, 0.0, depth_off);
        let strip_d = raycast_curb_distance(start_local).map_or(1.75_f32, |d| d.clamp(1.20, 4.50));
        let total_w = span_w + 0.35;
        let depth_steps = (strip_d / 1.15).ceil().max(1.0) as usize;
        let width_steps = if relief.is_some() {
            (total_w / 2.25).ceil().max(1.0) as usize
        } else {
            1
        };
        let sub_d = strip_d / depth_steps as f32;
        let sub_w = total_w / width_steps as f32;
        for di in 0..depth_steps {
            let frac = (di as f32 + 0.5) / depth_steps as f32;
            let along = (di as f32 + 0.5) * sub_d;
            for wi in 0..width_steps {
                let lat = -total_w * 0.5 + (wi as f32 + 0.5) * sub_w;
                let p_xz = start_local + frot * Vec3::new(lat, 0.0, along);
                let (mid_y, thick) = if relief.is_some() {
                    let mut min_c = sample_ground_y(p_xz.x, p_xz.z);
                    let mut max_c = min_c;
                    let c_ty = min_c;
                    for (dx_c, dz_c) in [
                        (-sub_w * 0.5, -sub_d * 0.5),
                        (sub_w * 0.5, -sub_d * 0.5),
                        (-sub_w * 0.5, sub_d * 0.5),
                        (sub_w * 0.5, sub_d * 0.5),
                    ] {
                        let q = p_xz + frot * Vec3::new(dx_c, 0.0, dz_c);
                        let qy = sample_ground_y(q.x, q.z);
                        min_c = min_c.min(qy);
                        max_c = max_c.max(qy);
                    }
                    let top_y = ((base_y + 0.036) * (1.0 - frac) + (c_ty + sidewalk_datum) * frac)
                        .max(max_c + 0.02);
                    let skirt_bot = min_c - 0.38;
                    let t = (top_y - skirt_bot).clamp(0.12, 4.5);
                    (top_y - t * 0.5, t)
                } else {
                    (base_y + 0.050, 0.10)
                };
                // Per-slab tonal warmth + plinth contact AO near the building threshold.
                let slab_ao = if di == 0 {
                    0.88
                } else {
                    0.96 + 0.04 * ((wi + di) % 2) as f32
                };
                draw_box_projected(
                    batch,
                    Vec3::new(p_xz.x, mid_y, p_xz.z),
                    frot,
                    Vec3::new(sub_w + 0.04, thick, sub_d + 0.04),
                    mul_tint(apron, slab_ao),
                    Surface::FrontageBroomConcrete,
                );
                if wi > 0 {
                    batch.oriented_box(
                        Vec3::new(p_xz.x, mid_y + thick * 0.5 + 0.002, p_xz.z)
                            + frot * Vec3::new(-sub_w * 0.5, 0.0, 0.0),
                        Vec3::new(0.038, 0.004, sub_d),
                        frot,
                        joint_seam,
                    );
                }
            }
        }
        return;
    }
    let start_local = center + frot * Vec3::new(0.0, 0.0, depth_off + 0.9);
    let walk_len = raycast_curb_distance(start_local).map_or(2.6_f32, |d| d.clamp(1.0, 7.5));
    let steps = (walk_len / 1.15).ceil().max(1.0) as usize;
    let sub_l = walk_len / steps as f32;
    for si in 0..steps {
        let frac = (si as f32 + 0.5) / steps as f32;
        let along = (si as f32 + 0.5) * sub_l;
        let p_xz = start_local + fwd * along;
        let (top_y, thick) = if relief.is_some() {
            let mut min_c = sample_ground_y(p_xz.x, p_xz.z);
            let mut max_c = min_c;
            let c_ty = min_c;
            for (dx_c, dz_c) in [
                (-0.92, -sub_l * 0.5),
                (0.92, -sub_l * 0.5),
                (-0.92, sub_l * 0.5),
                (0.92, sub_l * 0.5),
            ] {
                let q = p_xz + frot * Vec3::new(dx_c, 0.0, dz_c);
                let qy = sample_ground_y(q.x, q.z);
                min_c = min_c.min(qy);
                max_c = max_c.max(qy);
            }
            let top = ((base_y + 0.036) * (1.0 - frac) + (c_ty + sidewalk_datum) * frac)
                .max(max_c + 0.02);
            let t = (top - (min_c - 0.38)).clamp(0.12, 4.5);
            (top, t)
        } else {
            (base_y + sidewalk_datum, sidewalk_datum)
        };
        let slab_pos = Vec3::new(p_xz.x, top_y - thick * 0.5, p_xz.z);
        draw_box_projected(
            batch,
            slab_pos,
            frot,
            Vec3::new(1.85, thick, sub_l + 0.12),
            apron,
            Surface::FrontageBroomConcrete,
        );
        draw_box_projected(
            batch,
            Vec3::new(p_xz.x, top_y + 0.008, p_xz.z),
            frot,
            Vec3::new(0.96, 0.020, sub_l + 0.08),
            runner,
            Surface::CornerClaySetts,
        );
        for side in [-1.0_f32, 1.0] {
            let curb_pos =
                Vec3::new(p_xz.x, top_y + 0.018, p_xz.z) + frot * Vec3::new(side * 1.32, 0.0, 0.0);
            draw_box_projected(
                batch,
                curb_pos,
                frot,
                Vec3::new(0.14, 0.052, sub_l + 0.14),
                curb,
                Surface::Concrete,
            );
            if snow.active {
                let berm_h = snow.footpath_trench_berm_height_m.clamp(0.18, 0.44);
                let clear_half = (snow.footpath_trench_cleared_width_m * 0.5).clamp(0.55, 0.75);
                let berm_xz = p_xz + frot * Vec3::new(side * (clear_half + 0.42), 0.0, 0.0);
                let (b_top, b_thick) = if relief.is_some() {
                    let mut b_min = sample_ground_y(berm_xz.x, berm_xz.z);
                    let mut b_max = b_min;
                    for (dx_b, dz_b) in [
                        (-0.42, -sub_l * 0.5),
                        (0.42, -sub_l * 0.5),
                        (-0.42, sub_l * 0.5),
                        (0.42, sub_l * 0.5),
                    ] {
                        let q = berm_xz + frot * Vec3::new(dx_b, 0.0, dz_b);
                        let qy = sample_ground_y(q.x, q.z);
                        b_min = b_min.min(qy);
                        b_max = b_max.max(qy);
                    }
                    let bt = (b_max + berm_h * 0.75).max(top_y + berm_h * 0.40);
                    (bt, (bt - (b_min - 0.35)).clamp(berm_h, 3.2))
                } else {
                    (top_y + berm_h * 0.80, berm_h)
                };
                draw_box_projected(
                    batch,
                    Vec3::new(berm_xz.x, b_top - b_thick * 0.5, berm_xz.z),
                    frot,
                    Vec3::new(0.84, b_thick, sub_l + 0.14),
                    color([0.94, 0.96, 0.99], 1.0),
                    Surface::UpperLimewash,
                );
            }
        }
    }
    for side in [-1.0_f32, 1.0] {
        let shrub_xz = start_local + frot * Vec3::new(side * 2.15, 0.0, 0.45);
        let shrub_y = if relief.is_some() {
            sample_ground_y(shrub_xz.x, shrub_xz.z) + 0.03
        } else {
            base_y + 0.03
        };
        super::site_frontage::emit_layered_shrub(
            batch,
            Vec3::new(shrub_xz.x, shrub_y, shrub_xz.z),
            0.48,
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
            // Projecting limestone dormer cheeks with recessed `0.18 m` glazed openings & stone sills.
            let dormer_glass = color([0.16, 0.20, 0.24], 1.0);
            let dormer_dark = color([0.11, 0.13, 0.15], 1.0);
            for sx in [-hw * 0.48, hw * 0.48] {
                for (sz, z_sign) in [(-hd + 0.26, -1.0_f32), (hd - 0.26, 1.0_f32)] {
                    batch.surface_oriented_box(
                        center + rot * Vec3::new(sx, eave_y + 0.96, sz),
                        Vec3::new(0.95, 1.05, 0.72),
                        rot,
                        wall_tint,
                        Surface::UpperLimewash,
                    );
                    batch.surface_oriented_box(
                        center + rot * Vec3::new(sx, eave_y + 1.54, sz),
                        Vec3::new(1.12, 0.15, 0.88),
                        rot,
                        accent_tint,
                        Surface::ResidentialLimestone,
                    );
                    let face_z = sz + z_sign * 0.36;
                    let drot = if z_sign > 0.0 {
                        rot
                    } else {
                        rot * Quat::from_rotation_y(std::f32::consts::PI)
                    };
                    for js in [-0.34_f32, 0.34] {
                        draw_box_projected(
                            batch,
                            center
                                + rot * Vec3::new(sx + js, eave_y + 0.96, face_z + z_sign * 0.08),
                            rot,
                            Vec3::new(0.11, 0.78, 0.18),
                            trim_tint,
                            Surface::ResidentialLimestone,
                        );
                    }
                    // Dark dormer top soffit + projecting sill + central mullion + FacadeGlass pane.
                    batch.surface_oriented_box(
                        center + rot * Vec3::new(sx, eave_y + 1.33, face_z + z_sign * 0.08),
                        Vec3::new(0.60, 0.06, 0.18),
                        rot,
                        dormer_dark,
                        Surface::ResidentialLimestone,
                    );
                    draw_box_projected(
                        batch,
                        center + rot * Vec3::new(sx, eave_y + 0.54, face_z + z_sign * 0.105),
                        rot,
                        Vec3::new(0.86, 0.09, 0.23),
                        trim_tint,
                        Surface::ResidentialLimestone,
                    );
                    batch.surface_oriented_box(
                        center + rot * Vec3::new(sx, eave_y + 0.96, face_z + z_sign * 0.035),
                        Vec3::new(0.036, 0.74, 0.036),
                        rot,
                        dormer_dark,
                        Surface::ResidentialLimestone,
                    );
                    let gp = |u: f32, v: f32| {
                        center
                            + rot * Vec3::new(sx, eave_y + 0.96, face_z + z_sign * 0.018)
                            + drot * Vec3::new(u, v, 0.0)
                    };
                    batch.projected_surface_face_colors(
                        [
                            gp(-0.29, -0.37),
                            gp(0.29, -0.37),
                            gp(0.29, 0.37),
                            gp(-0.29, 0.37),
                        ],
                        [
                            mul_tint(dormer_glass, 0.72),
                            mul_tint(dormer_glass, 0.72),
                            dormer_glass,
                            dormer_glass,
                        ],
                        Surface::FacadeGlass,
                        SurfaceProjection {
                            origin: gp(-0.29, 0.37),
                            u: drot * Vec3::X,
                            v: Vec3::NEG_Y,
                        },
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
    let poche_cap = color(LINDEN_POCHE_RGB, 1.0);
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
                LINDEN_POCHE_SURFACE,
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
                    LINDEN_POCHE_SURFACE,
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
                LINDEN_POCHE_SURFACE,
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
                    LINDEN_POCHE_SURFACE,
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
        LINDEN_POCHE_SURFACE,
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
            LINDEN_POCHE_SURFACE,
        );
    }
}

/// ArchViz wall height (`m`) above finished interior floor for all `RotatedInteriorArchetype`s
/// (`OakAndBrassTavern`, `CornerBistroCafe`, `ArtisanAtelierShop`, `CourtyardTownhouse`, `CivicGalleryHall`).
const ROTATED_ARCHVIZ_WALL_H: f32 = 3.42;

/// Emit a rotated-interior cell split across shared ground/lower-wall geometry (`base_batch`),
/// ISO-only cutaway charcoal poché caps (`cutaway_batch`), and ArchViz-only full-height upper
/// walls, glazed mullioned windows, oak chair-rail/crown moldings, and framed doorway lintels
/// (`archviz_batch`). Keeps `ISO (PZ)` cutaway identical while giving `ArchVizPerspective` a
/// warm, watertight, windowed, ceiling-and-roof-enclosed interior (`D4`).
#[allow(clippy::too_many_arguments)]
fn emit_rotated_interior_cell_dual_mode(
    base_batch: &mut Batch,
    cutaway_batch: &mut Batch,
    archviz_batch: &mut Batch,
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
    // 1. Watertight floor slab shared by both ISO & ArchViz.
    draw_box_projected(
        base_batch,
        cell_c + Vec3::Y * (floor_y + 0.025),
        rot,
        Vec3::new(cell_w * 1.006, 0.05, cell_d * 1.006),
        fl_tint,
        fl_surf,
    );

    let ext_t = spec.exterior_wall_thickness_m.clamp(0.18, 0.22);
    let part_t = spec.interior_partition_thickness_m.clamp(0.10, 0.12);
    let poche_cap = color(LINDEN_POCHE_RGB, 1.0);
    let timber_oak = color([0.46, 0.30, 0.18], 1.0);
    let honey_oak = color([0.58, 0.39, 0.23], 1.0);
    let dark_walnut = color([0.30, 0.18, 0.11], 1.0);
    let brass_trim = color([0.84, 0.68, 0.32], 1.0);
    let inner_plaster = color([0.92, 0.88, 0.80], 1.0);
    let glass_tint = color([0.20, 0.28, 0.36], 1.0);
    let iso_cam_xz = Vec3::new(36.0, 0.0, 40.0).normalize();
    let base_y = floor_y + 0.05;
    let full_h = ROTATED_ARCHVIZ_WALL_H;
    let on_w = local_x == 0;
    let on_e = local_x + 1 == cols;
    let on_n = local_z == 0;
    let on_s = local_z + 1 == rows;
    let is_outer = on_w || on_e || on_n || on_s;
    let is_corner = (on_w || on_e) && (on_n || on_s);

    // 2. Passable outer perimeter cell == doorway portal! Keep open in ISO, and in ArchViz add a
    //    framed timber doorway head + full-height wall header (`2.26..3.42 m`) so no roof gap opens.
    if passable {
        if is_outer {
            let door_h = 2.26_f32;
            let header_h = (full_h - door_h).max(0.45);
            let header_mid = base_y + door_h + header_h * 0.5;
            for (active, sign) in [(on_w, -1.0_f32), (on_e, 1.0_f32)] {
                if !active {
                    continue;
                }
                let x_off = sign * (cell_w * 0.5 - ext_t * 0.5);
                let in_off = x_off - sign * (ext_t * 0.5 + 0.011);
                draw_box_projected(
                    archviz_batch,
                    cell_c + rot * Vec3::new(x_off, header_mid, 0.0),
                    rot,
                    Vec3::new(ext_t, header_h + 0.04, cell_d),
                    wall_tint,
                    wall_surf,
                );
                draw_box_projected(
                    archviz_batch,
                    cell_c + rot * Vec3::new(in_off, header_mid, 0.0),
                    rot,
                    Vec3::new(0.016, header_h + 0.02, cell_d * 0.98),
                    inner_plaster,
                    Surface::UpperLimewash,
                );
                draw_box_projected(
                    archviz_batch,
                    cell_c + rot * Vec3::new(x_off, base_y + door_h, 0.0),
                    rot,
                    Vec3::new(ext_t + 0.05, 0.09, cell_d),
                    dark_walnut,
                    Surface::DoorTimber,
                );
                for js in [-1.0_f32, 1.0] {
                    draw_box_projected(
                        archviz_batch,
                        cell_c
                            + rot * Vec3::new(x_off, base_y + door_h * 0.5, js * (cell_d * 0.47)),
                        rot,
                        Vec3::new(ext_t + 0.04, door_h, 0.08),
                        dark_walnut,
                        Surface::DoorTimber,
                    );
                }
            }
            for (active, sign) in [(on_n, -1.0_f32), (on_s, 1.0_f32)] {
                if !active {
                    continue;
                }
                let z_off = sign * (cell_d * 0.5 - ext_t * 0.5);
                let in_off = z_off - sign * (ext_t * 0.5 + 0.011);
                draw_box_projected(
                    archviz_batch,
                    cell_c + rot * Vec3::new(0.0, header_mid, z_off),
                    rot,
                    Vec3::new(cell_w, header_h + 0.04, ext_t),
                    wall_tint,
                    wall_surf,
                );
                draw_box_projected(
                    archviz_batch,
                    cell_c + rot * Vec3::new(0.0, header_mid, in_off),
                    rot,
                    Vec3::new(cell_w * 0.98, header_h + 0.02, 0.016),
                    inner_plaster,
                    Surface::UpperLimewash,
                );
                draw_box_projected(
                    archviz_batch,
                    cell_c + rot * Vec3::new(0.0, base_y + door_h, z_off),
                    rot,
                    Vec3::new(cell_w, 0.09, ext_t + 0.05),
                    dark_walnut,
                    Surface::DoorTimber,
                );
                for js in [-1.0_f32, 1.0] {
                    draw_box_projected(
                        archviz_batch,
                        cell_c
                            + rot * Vec3::new(js * (cell_w * 0.47), base_y + door_h * 0.5, z_off),
                        rot,
                        Vec3::new(0.08, door_h, ext_t + 0.04),
                        dark_walnut,
                        Surface::DoorTimber,
                    );
                }
            }
        }
        return;
    }

    let lx = local_x;
    let lz = local_z;
    let has_window_bay = is_outer && !is_corner && ((lx + lz) & 1) == 0;

    // Helper: emit ArchViz full-height upper wall (`0.86..3.42 m`) with optional glazed mullioned window.
    let emit_upper_ext_segment = |batch: &mut Batch,
                                  along_z: bool,
                                  offset_perp: f32,
                                  in_sign: f32,
                                  offset_along: f32,
                                  span: f32,
                                  windowed: bool| {
        let up_y0 = base_y + 0.86;
        let up_y1 = base_y + full_h + 0.02;
        let up_h = up_y1 - up_y0;
        let in_off = offset_perp - in_sign * (ext_t * 0.5 + 0.011);
        let mk_pos = |along: f32, y: f32, perp: f32| {
            if along_z {
                cell_c + rot * Vec3::new(perp, y, along)
            } else {
                cell_c + rot * Vec3::new(along, y, perp)
            }
        };
        let mk_sz = |s_along: f32, sy: f32, s_perp: f32| {
            if along_z {
                Vec3::new(s_perp, sy, s_along)
            } else {
                Vec3::new(s_along, sy, s_perp)
            }
        };
        // Moulded oak wainscoting cap rail (`y = 0.905 m`) with antique-brass beading,
        // upper walnut picture rail (`y = 2.66 m`), and stepped crown cornice (`y = full_h - 0.07 m`).
        draw_box_projected(
            batch,
            mk_pos(offset_along, base_y + 0.905, in_off - in_sign * 0.022),
            rot,
            mk_sz(span * 0.995, 0.068, 0.044),
            honey_oak,
            Surface::LibraryReadingOak,
        );
        draw_box_projected(
            batch,
            mk_pos(offset_along, base_y + 0.946, in_off - in_sign * 0.016),
            rot,
            mk_sz(span * 0.99, 0.014, 0.024),
            brass_trim,
            Surface::Sheet,
        );
        draw_box_projected(
            batch,
            mk_pos(offset_along, base_y + 2.66, in_off - in_sign * 0.014),
            rot,
            mk_sz(span * 0.99, 0.048, 0.028),
            timber_oak,
            Surface::DoorTimber,
        );
        draw_box_projected(
            batch,
            mk_pos(
                offset_along,
                base_y + full_h - 0.065,
                in_off - in_sign * 0.024,
            ),
            rot,
            mk_sz(span * 0.995, 0.13, 0.048),
            dark_walnut,
            Surface::DoorTimber,
        );
        draw_box_projected(
            batch,
            mk_pos(
                offset_along,
                base_y + full_h - 0.142,
                in_off - in_sign * 0.015,
            ),
            rot,
            mk_sz(span * 0.99, 0.032, 0.028),
            honey_oak,
            Surface::LibraryReadingOak,
        );
        if windowed && span >= 0.85 {
            let sill_y = base_y + 1.06;
            let head_y = base_y + 2.48;
            let low_h = (sill_y - up_y0).max(0.10);
            let hi_h = (up_y1 - head_y).max(0.30);
            let win_h = head_y - sill_y;
            let pier_w = (span * 0.16).clamp(0.12, 0.24);
            let win_w = (span - pier_w * 2.0).max(0.42);
            // Lower apron below window sill + upper header above window lintel.
            for (seg_y, seg_h) in [(up_y0 + low_h * 0.5, low_h), (head_y + hi_h * 0.5, hi_h)] {
                draw_box_projected(
                    batch,
                    mk_pos(offset_along, seg_y, offset_perp),
                    rot,
                    mk_sz(span, seg_h, ext_t),
                    wall_tint,
                    wall_surf,
                );
                draw_box_projected(
                    batch,
                    mk_pos(offset_along, seg_y, in_off),
                    rot,
                    mk_sz(span * 0.98, seg_h, 0.016),
                    inner_plaster,
                    Surface::UpperLimewash,
                );
            }
            // Flanking masonry piers left & right of window opening.
            for ps in [-1.0_f32, 1.0] {
                let p_along = offset_along + ps * (win_w * 0.5 + pier_w * 0.5);
                let mid_y = 0.5 * (sill_y + head_y);
                draw_box_projected(
                    batch,
                    mk_pos(p_along, mid_y, offset_perp),
                    rot,
                    mk_sz(pier_w + 0.01, win_h + 0.02, ext_t),
                    wall_tint,
                    wall_surf,
                );
                draw_box_projected(
                    batch,
                    mk_pos(p_along, mid_y, in_off),
                    rot,
                    mk_sz(pier_w, win_h + 0.02, 0.016),
                    inner_plaster,
                    Surface::UpperLimewash,
                );
                // Sculpted walnut interior window architrave jamb casing.
                let jamb_along = offset_along + ps * (win_w * 0.5 + 0.042);
                draw_box_projected(
                    batch,
                    mk_pos(jamb_along, mid_y, in_off - in_sign * 0.016),
                    rot,
                    mk_sz(0.084, win_h + 0.14, 0.032),
                    dark_walnut,
                    Surface::DoorTimber,
                );
            }
            // Timber window sill, apron corbel, lintel casing, brass curtain rod & recessed glass.
            let mid_y = 0.5 * (sill_y + head_y);
            draw_box_projected(
                batch,
                mk_pos(offset_along, sill_y, offset_perp - in_sign * 0.018),
                rot,
                mk_sz(win_w + 0.22, 0.075, ext_t + 0.13),
                honey_oak,
                Surface::LibraryReadingOak,
            );
            draw_box_projected(
                batch,
                mk_pos(offset_along, sill_y - 0.062, in_off - in_sign * 0.016),
                rot,
                mk_sz(win_w + 0.14, 0.052, 0.028),
                dark_walnut,
                Surface::DoorTimber,
            );
            draw_box_projected(
                batch,
                mk_pos(offset_along, head_y + 0.03, offset_perp - in_sign * 0.014),
                rot,
                mk_sz(win_w + 0.22, 0.095, ext_t + 0.10),
                dark_walnut,
                Surface::DoorTimber,
            );
            draw_box_projected(
                batch,
                mk_pos(offset_along, head_y + 0.12, in_off - in_sign * 0.034),
                rot,
                mk_sz(win_w + 0.26, 0.026, 0.026),
                brass_trim,
                Surface::Sheet,
            );
            // Vertical & horizontal timber muntins.
            draw_box_projected(
                batch,
                mk_pos(offset_along, mid_y, offset_perp),
                rot,
                mk_sz(0.055, win_h, 0.075),
                dark_walnut,
                Surface::DoorTimber,
            );
            draw_box_projected(
                batch,
                mk_pos(offset_along, mid_y + 0.08, offset_perp),
                rot,
                mk_sz(win_w, 0.05, 0.075),
                dark_walnut,
                Surface::DoorTimber,
            );
            // Glazed pane centered inside wall thickness (`FacadeGlass`).
            draw_box_projected(
                batch,
                mk_pos(offset_along, mid_y, offset_perp),
                rot,
                mk_sz(win_w - 0.02, win_h - 0.04, 0.036),
                glass_tint,
                Surface::FacadeGlass,
            );
        } else {
            // Solid full-height upper exterior & interior plastered wall.
            let mid_y = 0.5 * (up_y0 + up_y1);
            draw_box_projected(
                batch,
                mk_pos(offset_along, mid_y, offset_perp),
                rot,
                mk_sz(span, up_h, ext_t),
                wall_tint,
                wall_surf,
            );
            draw_box_projected(
                batch,
                mk_pos(offset_along, mid_y, in_off),
                rot,
                mk_sz(span * 0.98, up_h, 0.016),
                inner_plaster,
                Surface::UpperLimewash,
            );
            // Warm framed wall art & antique-brass tavern mirrors mounted on solid ArchViz bays.
            if !is_corner && span >= 0.88 {
                let art_w = (span * 0.62).clamp(0.56, 0.92);
                let art_h = 0.72_f32;
                let art_y = base_y + 1.84;
                let frame_off = in_off - in_sign * 0.022;
                let is_mirror = (lx.wrapping_mul(3) + lz.wrapping_mul(5)).rem_euclid(3) == 0;
                // Outer carved walnut frame + antique-brass inner fillet.
                draw_box_projected(
                    batch,
                    mk_pos(offset_along, art_y, frame_off),
                    rot,
                    mk_sz(art_w + 0.11, art_h + 0.11, 0.034),
                    dark_walnut,
                    Surface::DoorTimber,
                );
                draw_box_projected(
                    batch,
                    mk_pos(offset_along, art_y, frame_off - in_sign * 0.014),
                    rot,
                    mk_sz(art_w + 0.045, art_h + 0.045, 0.018),
                    brass_trim,
                    Surface::Sheet,
                );
                if is_mirror {
                    // Bevelled antique tavern wall mirror (`Surface::FacadeGlass`).
                    draw_box_projected(
                        batch,
                        mk_pos(offset_along, art_y, frame_off - in_sign * 0.022),
                        rot,
                        mk_sz(art_w - 0.02, art_h - 0.02, 0.014),
                        color([0.36, 0.42, 0.46], 1.0),
                        Surface::FacadeGlass,
                    );
                } else {
                    // Warm oil-painted canvas in amber-ochre / maritime-slate / burgundy-gold tones.
                    let canvas_palette = [
                        color([0.62, 0.36, 0.20], 1.0),
                        color([0.24, 0.36, 0.42], 1.0),
                        color([0.52, 0.24, 0.22], 1.0),
                        color([0.46, 0.48, 0.30], 1.0),
                    ];
                    let c_idx = ((lx.abs() + lz.abs() * 3) as usize) % canvas_palette.len();
                    draw_box_projected(
                        batch,
                        mk_pos(offset_along, art_y, frame_off - in_sign * 0.022),
                        rot,
                        mk_sz(art_w - 0.02, art_h - 0.02, 0.014),
                        canvas_palette[c_idx],
                        Surface::CinemaCloth,
                    );
                }
                // Slim antique-brass gallery picture-light bar crowning the frame.
                draw_box_projected(
                    batch,
                    mk_pos(
                        offset_along,
                        art_y + art_h * 0.5 + 0.10,
                        frame_off - in_sign * 0.046,
                    ),
                    rot,
                    mk_sz(art_w * 0.46, 0.028, 0.052),
                    brass_trim,
                    Surface::Sheet,
                );
            }
        }
    };

    if is_outer {
        let wh = 0.88_f32;
        let cap_h = 0.056_f32;
        let skirt_h = 0.135_f32;
        for (active, sign) in [(on_w, -1.0_f32), (on_e, 1.0_f32)] {
            if !active {
                continue;
            }
            let x_off = sign * (cell_w * 0.5 - ext_t * 0.5);
            let in_off = x_off - sign * (ext_t * 0.5 + 0.011);
            let span_z = cell_d;
            let outward_world = rot * Vec3::new(sign, 0.0, 0.0);
            let iso_wall_h = if outward_world.dot(iso_cam_xz) < 0.12 {
                1.48_f32
            } else {
                0.94_f32
            };
            draw_box_projected(
                base_batch,
                cell_c + rot * Vec3::new(x_off, base_y + wh * 0.5, 0.0),
                rot,
                Vec3::new(ext_t, wh, span_z),
                wall_tint,
                wall_surf,
            );
            // Warm oak wainscoting panels + vertical recessed-panel stiles + stepped walnut plinth.
            draw_box_projected(
                base_batch,
                cell_c + rot * Vec3::new(in_off, base_y + wh * 0.5 - 0.004, 0.0),
                rot,
                Vec3::new(0.016, wh - 0.008, span_z * 0.985),
                timber_oak,
                Surface::DoorTimber,
            );
            for stile_z in [-span_z * 0.32, 0.0, span_z * 0.32] {
                draw_box_projected(
                    base_batch,
                    cell_c + rot * Vec3::new(in_off - sign * 0.011, base_y + wh * 0.52, stile_z),
                    rot,
                    Vec3::new(0.016, wh - 0.16, 0.068),
                    honey_oak,
                    Surface::LibraryReadingOak,
                );
            }
            draw_box_projected(
                base_batch,
                cell_c
                    + rot * Vec3::new(in_off - sign * 0.013, base_y + skirt_h * 0.5 + 0.001, 0.0),
                rot,
                Vec3::new(0.024, skirt_h, span_z * 0.99),
                dark_walnut,
                Surface::DoorTimber,
            );
            draw_box_projected(
                base_batch,
                cell_c + rot * Vec3::new(in_off - sign * 0.018, base_y + skirt_h + 0.010, 0.0),
                rot,
                Vec3::new(0.018, 0.020, span_z * 0.99),
                honey_oak,
                Surface::LibraryReadingOak,
            );
            // ISO-only raised architectural-model cutaway extension + matte charcoal-black poché cap.
            let iso_ext_h = (iso_wall_h - wh).max(0.04);
            draw_box_projected(
                cutaway_batch,
                cell_c + rot * Vec3::new(x_off, base_y + wh + iso_ext_h * 0.5, 0.0),
                rot,
                Vec3::new(ext_t, iso_ext_h, span_z),
                wall_tint,
                wall_surf,
            );
            draw_box_projected(
                cutaway_batch,
                cell_c + rot * Vec3::new(in_off, base_y + wh + iso_ext_h * 0.5, 0.0),
                rot,
                Vec3::new(0.016, iso_ext_h, span_z * 0.98),
                inner_plaster,
                Surface::UpperLimewash,
            );
            draw_box_projected(
                cutaway_batch,
                cell_c + rot * Vec3::new(in_off - sign * 0.020, base_y + 0.905, 0.0),
                rot,
                Vec3::new(0.038, 0.060, span_z * 0.99),
                honey_oak,
                Surface::LibraryReadingOak,
            );
            draw_box_projected(
                cutaway_batch,
                cell_c + rot * Vec3::new(x_off, base_y + iso_wall_h + cap_h * 0.5 + 0.003, 0.0),
                rot,
                Vec3::new(ext_t + 0.026, cap_h, span_z),
                poche_cap,
                LINDEN_POCHE_SURFACE,
            );
            // ArchViz full-height upper wall + glazed window / framed artwork.
            emit_upper_ext_segment(
                archviz_batch,
                true,
                x_off,
                sign,
                0.0,
                span_z,
                has_window_bay,
            );

            let in_dx = if sign < 0.0 { 1 } else { -1 };
            let nx = lx + in_dx;
            if nx > 0 && nx + 1 < cols && lz > 0 && lz + 1 < rows && solid_at(nx, lz) {
                let arm_len = (cell_w - ext_t - 0.004).max(0.08);
                let arm_x = x_off - sign * (ext_t * 0.5 + 0.004 + arm_len * 0.5);
                let ph = 0.82_f32;
                let iso_ph = 1.30_f32;
                draw_box_projected(
                    base_batch,
                    cell_c + rot * Vec3::new(arm_x, base_y + ph * 0.5, 0.0),
                    rot,
                    Vec3::new(arm_len, ph, part_t),
                    timber_oak,
                    Surface::DoorTimber,
                );
                draw_box_projected(
                    base_batch,
                    cell_c + rot * Vec3::new(arm_x, base_y + skirt_h * 0.5 + 0.001, 0.0),
                    rot,
                    Vec3::new(arm_len, skirt_h, part_t + 0.026),
                    dark_walnut,
                    Surface::DoorTimber,
                );
                let iso_ext_ph = iso_ph - ph;
                draw_box_projected(
                    cutaway_batch,
                    cell_c + rot * Vec3::new(arm_x, base_y + ph + iso_ext_ph * 0.5, 0.0),
                    rot,
                    Vec3::new(arm_len, iso_ext_ph, part_t),
                    part_tint,
                    Surface::UpperLimewash,
                );
                draw_box_projected(
                    cutaway_batch,
                    cell_c + rot * Vec3::new(arm_x, base_y + 0.84, 0.0),
                    rot,
                    Vec3::new(arm_len, 0.056, part_t + 0.036),
                    honey_oak,
                    Surface::LibraryReadingOak,
                );
                draw_box_projected(
                    cutaway_batch,
                    cell_c + rot * Vec3::new(arm_x, base_y + iso_ph + cap_h * 0.5 + 0.003, 0.0),
                    rot,
                    Vec3::new(arm_len, cap_h, part_t + 0.024),
                    poche_cap,
                    LINDEN_POCHE_SURFACE,
                );
                let up_h = full_h - ph + 0.04;
                draw_box_projected(
                    archviz_batch,
                    cell_c + rot * Vec3::new(arm_x, base_y + ph - 0.02 + up_h * 0.5, 0.0),
                    rot,
                    Vec3::new(arm_len, up_h, part_t),
                    part_tint,
                    Surface::UpperLimewash,
                );
                draw_box_projected(
                    archviz_batch,
                    cell_c + rot * Vec3::new(arm_x, base_y + 0.85, 0.0),
                    rot,
                    Vec3::new(arm_len, 0.064, part_t + 0.040),
                    honey_oak,
                    Surface::LibraryReadingOak,
                );
            }
        }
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
            let outward_world = rot * Vec3::new(0.0, 0.0, sign);
            let iso_wall_h = if outward_world.dot(iso_cam_xz) < 0.12 {
                1.48_f32
            } else {
                0.94_f32
            };
            draw_box_projected(
                base_batch,
                cell_c + rot * Vec3::new(ns_x_off, base_y + wh * 0.5, z_off),
                rot,
                Vec3::new(ns_span_x, wh, ext_t),
                wall_tint,
                wall_surf,
            );
            draw_box_projected(
                base_batch,
                cell_c + rot * Vec3::new(ns_x_off, base_y + wh * 0.5 - 0.004, in_off),
                rot,
                Vec3::new(ns_span_x * 0.985, wh - 0.008, 0.016),
                timber_oak,
                Surface::DoorTimber,
            );
            for stile_x in [-ns_span_x * 0.32, 0.0, ns_span_x * 0.32] {
                draw_box_projected(
                    base_batch,
                    cell_c
                        + rot
                            * Vec3::new(
                                ns_x_off + stile_x,
                                base_y + wh * 0.52,
                                in_off - sign * 0.011,
                            ),
                    rot,
                    Vec3::new(0.068, wh - 0.16, 0.016),
                    honey_oak,
                    Surface::LibraryReadingOak,
                );
            }
            draw_box_projected(
                base_batch,
                cell_c
                    + rot
                        * Vec3::new(
                            ns_x_off,
                            base_y + skirt_h * 0.5 + 0.001,
                            in_off - sign * 0.013,
                        ),
                rot,
                Vec3::new(ns_span_x * 0.99, skirt_h, 0.024),
                dark_walnut,
                Surface::DoorTimber,
            );
            draw_box_projected(
                base_batch,
                cell_c + rot * Vec3::new(ns_x_off, base_y + skirt_h + 0.010, in_off - sign * 0.018),
                rot,
                Vec3::new(ns_span_x * 0.99, 0.020, 0.018),
                honey_oak,
                Surface::LibraryReadingOak,
            );
            let iso_ext_h = (iso_wall_h - wh).max(0.04);
            draw_box_projected(
                cutaway_batch,
                cell_c + rot * Vec3::new(ns_x_off, base_y + wh + iso_ext_h * 0.5, z_off),
                rot,
                Vec3::new(ns_span_x, iso_ext_h, ext_t),
                wall_tint,
                wall_surf,
            );
            draw_box_projected(
                cutaway_batch,
                cell_c + rot * Vec3::new(ns_x_off, base_y + wh + iso_ext_h * 0.5, in_off),
                rot,
                Vec3::new(ns_span_x * 0.98, iso_ext_h, 0.016),
                inner_plaster,
                Surface::UpperLimewash,
            );
            draw_box_projected(
                cutaway_batch,
                cell_c + rot * Vec3::new(ns_x_off, base_y + 0.905, in_off - sign * 0.020),
                rot,
                Vec3::new(ns_span_x * 0.99, 0.060, 0.038),
                honey_oak,
                Surface::LibraryReadingOak,
            );
            draw_box_projected(
                cutaway_batch,
                cell_c
                    + rot * Vec3::new(ns_x_off, base_y + iso_wall_h + cap_h * 0.5 + 0.003, z_off),
                rot,
                Vec3::new(ns_span_x, cap_h, ext_t + 0.026),
                poche_cap,
                LINDEN_POCHE_SURFACE,
            );
            emit_upper_ext_segment(
                archviz_batch,
                false,
                z_off,
                sign,
                ns_x_off,
                ns_span_x,
                has_window_bay,
            );

            let in_dz = if sign < 0.0 { 1 } else { -1 };
            let nz = lz + in_dz;
            if lx > 0 && lx + 1 < cols && nz > 0 && nz + 1 < rows && solid_at(lx, nz) {
                let arm_len = (cell_d - ext_t - 0.004).max(0.08);
                let arm_z = z_off - sign * (ext_t * 0.5 + 0.004 + arm_len * 0.5);
                let ph = 0.82_f32;
                let iso_ph = 1.30_f32;
                draw_box_projected(
                    base_batch,
                    cell_c + rot * Vec3::new(0.0, base_y + ph * 0.5, arm_z),
                    rot,
                    Vec3::new(part_t, ph, arm_len),
                    timber_oak,
                    Surface::DoorTimber,
                );
                draw_box_projected(
                    base_batch,
                    cell_c + rot * Vec3::new(0.0, base_y + skirt_h * 0.5 + 0.001, arm_z),
                    rot,
                    Vec3::new(part_t + 0.026, skirt_h, arm_len),
                    dark_walnut,
                    Surface::DoorTimber,
                );
                let iso_ext_ph = iso_ph - ph;
                draw_box_projected(
                    cutaway_batch,
                    cell_c + rot * Vec3::new(0.0, base_y + ph + iso_ext_ph * 0.5, arm_z),
                    rot,
                    Vec3::new(part_t, iso_ext_ph, arm_len),
                    part_tint,
                    Surface::UpperLimewash,
                );
                draw_box_projected(
                    cutaway_batch,
                    cell_c + rot * Vec3::new(0.0, base_y + 0.84, arm_z),
                    rot,
                    Vec3::new(part_t + 0.036, 0.056, arm_len),
                    honey_oak,
                    Surface::LibraryReadingOak,
                );
                draw_box_projected(
                    cutaway_batch,
                    cell_c + rot * Vec3::new(0.0, base_y + iso_ph + cap_h * 0.5 + 0.003, arm_z),
                    rot,
                    Vec3::new(part_t + 0.024, cap_h, arm_len),
                    poche_cap,
                    LINDEN_POCHE_SURFACE,
                );
                let up_h = full_h - ph + 0.04;
                draw_box_projected(
                    archviz_batch,
                    cell_c + rot * Vec3::new(0.0, base_y + ph - 0.02 + up_h * 0.5, arm_z),
                    rot,
                    Vec3::new(part_t, up_h, arm_len),
                    part_tint,
                    Surface::UpperLimewash,
                );
                draw_box_projected(
                    archviz_batch,
                    cell_c + rot * Vec3::new(0.0, base_y + 0.85, arm_z),
                    rot,
                    Vec3::new(part_t + 0.040, 0.064, arm_len),
                    honey_oak,
                    Surface::LibraryReadingOak,
                );
            }
        }
        return;
    }

    // Pure interior partition (`0.10..0.12 m`): wainscoted oak base in shared batch, raised
    // plaster + pitch-black poché cap in ISO batch, full-height trimmed partition in ArchViz batch.
    let ph = 0.82_f32;
    let iso_ph = 1.30_f32;
    let iso_ext_ph = iso_ph - ph;
    let cap_h = 0.052_f32;
    let skirt_h = 0.130_f32;
    let up_h = full_h - ph + 0.04;
    draw_box_projected(
        base_batch,
        cell_c + Vec3::Y * (base_y + ph * 0.5),
        rot,
        Vec3::new(part_t, ph, part_t),
        timber_oak,
        Surface::DoorTimber,
    );
    draw_box_projected(
        base_batch,
        cell_c + Vec3::Y * (base_y + skirt_h * 0.5 + 0.001),
        rot,
        Vec3::new(part_t + 0.026, skirt_h, part_t + 0.026),
        dark_walnut,
        Surface::DoorTimber,
    );
    draw_box_projected(
        cutaway_batch,
        cell_c + Vec3::Y * (base_y + ph + iso_ext_ph * 0.5),
        rot,
        Vec3::new(part_t, iso_ext_ph, part_t),
        part_tint,
        Surface::UpperLimewash,
    );
    draw_box_projected(
        cutaway_batch,
        cell_c + Vec3::Y * (base_y + iso_ph + cap_h * 0.5 + 0.003),
        rot,
        Vec3::new(part_t + 0.024, cap_h, part_t + 0.024),
        poche_cap,
        LINDEN_POCHE_SURFACE,
    );
    draw_box_projected(
        archviz_batch,
        cell_c + Vec3::Y * (base_y + ph - 0.02 + up_h * 0.5),
        rot,
        Vec3::new(part_t, up_h, part_t),
        part_tint,
        Surface::UpperLimewash,
    );
    draw_box_projected(
        archviz_batch,
        cell_c + Vec3::Y * (base_y + 0.85),
        rot,
        Vec3::new(part_t + 0.040, 0.064, part_t + 0.040),
        honey_oak,
        Surface::LibraryReadingOak,
    );
    for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        if !solid_at(lx + dx, lz + dz) {
            continue;
        }
        let half_cell = if dx != 0 { cell_w * 0.5 } else { cell_d * 0.5 };
        let span = (half_cell - part_t * 0.5 - 0.002).max(0.04);
        let center_dist = part_t * 0.5 + 0.002 + span * 0.5;
        let off = Vec3::new(dx as f32 * center_dist, 0.0, dz as f32 * center_dist);
        let (sz, sk_sz, rail_sz, ext_sz, cp_sz, up_sz) = if dx != 0 {
            (
                Vec3::new(span, ph, part_t),
                Vec3::new(span, skirt_h, part_t + 0.026),
                Vec3::new(span, 0.064, part_t + 0.040),
                Vec3::new(span, iso_ext_ph, part_t),
                Vec3::new(span, cap_h, part_t + 0.024),
                Vec3::new(span, up_h, part_t),
            )
        } else {
            (
                Vec3::new(part_t, ph, span),
                Vec3::new(part_t + 0.026, skirt_h, span),
                Vec3::new(part_t + 0.040, 0.064, span),
                Vec3::new(part_t, iso_ext_ph, span),
                Vec3::new(part_t + 0.024, cap_h, span),
                Vec3::new(part_t, up_h, span),
            )
        };
        draw_box_projected(
            base_batch,
            cell_c + rot * (off + Vec3::Y * (base_y + ph * 0.5)),
            rot,
            sz,
            timber_oak,
            Surface::DoorTimber,
        );
        draw_box_projected(
            base_batch,
            cell_c + rot * (off + Vec3::Y * (base_y + skirt_h * 0.5 + 0.001)),
            rot,
            sk_sz,
            dark_walnut,
            Surface::DoorTimber,
        );
        draw_box_projected(
            cutaway_batch,
            cell_c + rot * (off + Vec3::Y * (base_y + ph + iso_ext_ph * 0.5)),
            rot,
            ext_sz,
            part_tint,
            Surface::UpperLimewash,
        );
        draw_box_projected(
            cutaway_batch,
            cell_c + rot * (off + Vec3::Y * (base_y + 0.85)),
            rot,
            rail_sz,
            honey_oak,
            Surface::LibraryReadingOak,
        );
        draw_box_projected(
            cutaway_batch,
            cell_c + rot * (off + Vec3::Y * (base_y + iso_ph + cap_h * 0.5 + 0.003)),
            rot,
            cp_sz,
            poche_cap,
            LINDEN_POCHE_SURFACE,
        );
        draw_box_projected(
            archviz_batch,
            cell_c + rot * (off + Vec3::Y * (base_y + ph - 0.02 + up_h * 0.5)),
            rot,
            up_sz,
            part_tint,
            Surface::UpperLimewash,
        );
        draw_box_projected(
            archviz_batch,
            cell_c + rot * (off + Vec3::Y * (base_y + 0.85)),
            rot,
            rail_sz,
            honey_oak,
            Surface::LibraryReadingOak,
        );
    }
}

/// Emit the ArchViz-only timber plank ceiling, exposed dark-oak structural rafters, exterior
/// pitched gable roof, hanging brass pendant chandeliers, warm wall sconces, and interior
/// `PointLight` anchors for a `RotatedInteriorArchetype` or standalone `CivicInterior` (`D4`).
#[allow(clippy::too_many_arguments)]
fn emit_rotated_interior_archviz_roof_and_lights(
    archviz_batch: &mut Batch,
    archviz_bulbs: &mut Batch,
    light_positions: &mut Vec<Vec3>,
    center: Vec3,
    rot: Quat,
    floor_y: f32,
    hw: f32,
    hd: f32,
    wall_tint: Tint,
    wall_surf: Surface,
    roof_tint: Tint,
    roof_surf: Surface,
    style_hash: u64,
) {
    let ceil_y = floor_y + 0.05 + ROTATED_ARCHVIZ_WALL_H;
    let ceil_wood = color([0.52, 0.35, 0.21], 1.0);
    let beam_walnut = color([0.30, 0.18, 0.10], 1.0);
    let brass = color([0.88, 0.72, 0.34], 1.0);
    let aged_brass = color([0.66, 0.52, 0.24], 1.0);
    let dark_iron = color([0.16, 0.17, 0.20], 1.0);
    let warm_glow = color([1.0, 0.80, 0.44], 1.15);

    // 1. Continuous warm timber-planked interior ceiling deck sealing the room overhead.
    draw_box_projected(
        archviz_batch,
        center + Vec3::Y * (ceil_y + 0.06),
        rot,
        Vec3::new(hw * 2.0 + 0.16, 0.14, hd * 2.0 + 0.16),
        ceil_wood,
        Surface::UpperBoards,
    );
    // 2. Exposed dark-walnut ceiling rafters + wall corbel knee-braces running across the span.
    let beam_count = ((hw * 2.0) / 2.25).round().clamp(3.0, 7.0) as i32;
    for bi in 0..beam_count {
        let frac = (bi as f32 + 0.5) / beam_count as f32;
        let bx = -hw + 0.45 + (hw * 2.0 - 0.90) * frac;
        draw_box_projected(
            archviz_batch,
            center + rot * Vec3::new(bx, ceil_y - 0.10, 0.0),
            rot,
            Vec3::new(0.18, 0.20, (hd * 2.0 - 0.32).max(1.2)),
            beam_walnut,
            Surface::DoorTimber,
        );
        for sz in [-1.0_f32, 1.0] {
            draw_box_projected(
                archviz_batch,
                center + rot * Vec3::new(bx, ceil_y - 0.28, sz * (hd - 0.34)),
                rot,
                Vec3::new(0.14, 0.24, 0.22),
                beam_walnut,
                Surface::DoorTimber,
            );
        }
    }
    // 3. Complete exterior pitched gable roof crowning the ArchViz building shell.
    let ridge_h = (hw.min(hd) * 0.46).clamp(1.45, 2.55);
    draw_gable_roof(
        archviz_batch,
        center,
        rot,
        hw + 0.10,
        hd + 0.10,
        ceil_y + 0.12,
        ridge_h,
        wall_tint,
        wall_surf,
        roof_tint,
        roof_surf,
        style_hash,
    );
    // 4. Sculpted tiered antique-brass pendant shades hung gracefully at `y = floor_y + 2.42 m`
    //    so warm brass shades & frosted amber globes frame the upper ArchViz dining composition.
    let pendant_xs: &[f32] = if hw >= 4.2 {
        &[-hw * 0.40, 0.0, hw * 0.40]
    } else {
        &[-hw * 0.34, hw * 0.34]
    };
    let lamp_y = (floor_y + 2.44).min(ceil_y - 0.62);
    let stem_len = (ceil_y - lamp_y).max(0.45);
    for &px in pendant_xs {
        // Brass ceiling rosette canopy + slim dark-iron suspension rod + tiered flared brass dome shade.
        draw_box_projected(
            archviz_batch,
            center + rot * Vec3::new(px, ceil_y - 0.03, 0.0),
            rot,
            Vec3::new(0.22, 0.06, 0.22),
            aged_brass,
            Surface::Sheet,
        );
        draw_box_projected(
            archviz_batch,
            center + rot * Vec3::new(px, ceil_y - stem_len * 0.5, 0.0),
            rot,
            Vec3::new(0.030, stem_len, 0.030),
            dark_iron,
            Surface::Sheet,
        );
        draw_box_projected(
            archviz_batch,
            center + rot * Vec3::new(px, lamp_y + 0.18, 0.0),
            rot,
            Vec3::new(0.18, 0.08, 0.18),
            aged_brass,
            Surface::Sheet,
        );
        draw_box_projected(
            archviz_batch,
            center + rot * Vec3::new(px, lamp_y + 0.11, 0.0),
            rot,
            Vec3::new(0.34, 0.08, 0.34),
            brass,
            Surface::Sheet,
        );
        draw_box_projected(
            archviz_batch,
            center + rot * Vec3::new(px, lamp_y + 0.04, 0.0),
            rot,
            Vec3::new(0.50, 0.075, 0.50),
            brass,
            Surface::Sheet,
        );
        draw_box_projected(
            archviz_batch,
            center + rot * Vec3::new(px, lamp_y - 0.005, 0.0),
            rot,
            Vec3::new(0.54, 0.022, 0.54),
            aged_brass,
            Surface::Sheet,
        );
        let bulb_pos = center + rot * Vec3::new(px, lamp_y - 0.07, 0.0);
        archviz_bulbs.oriented_box(bulb_pos, Vec3::new(0.19, 0.14, 0.19), rot, warm_glow);
        light_positions.push(bulb_pos - Vec3::Y * 0.18);
    }
    // 5. Sculpted antique-brass tavern wall sconce lanterns (`y = floor_y + 2.02 m`).
    let sconce_y = floor_y + 2.02;
    for side_z in [-1.0_f32, 1.0] {
        let wz = side_z * (hd - 0.25);
        for sx in [-hw * 0.46, 0.0, hw * 0.46] {
            // Walnut backplate + projecting brass arm + lantern cap/base + amber candle globe.
            draw_box_projected(
                archviz_batch,
                center + rot * Vec3::new(sx, sconce_y, wz),
                rot,
                Vec3::new(0.16, 0.28, 0.036),
                beam_walnut,
                Surface::DoorTimber,
            );
            draw_box_projected(
                archviz_batch,
                center + rot * Vec3::new(sx, sconce_y - 0.04, wz - side_z * 0.065),
                rot,
                Vec3::new(0.036, 0.036, 0.12),
                aged_brass,
                Surface::Sheet,
            );
            draw_box_projected(
                archviz_batch,
                center + rot * Vec3::new(sx, sconce_y + 0.14, wz - side_z * 0.10),
                rot,
                Vec3::new(0.16, 0.036, 0.16),
                brass,
                Surface::Sheet,
            );
            draw_box_projected(
                archviz_batch,
                center + rot * Vec3::new(sx, sconce_y - 0.04, wz - side_z * 0.10),
                rot,
                Vec3::new(0.15, 0.032, 0.15),
                aged_brass,
                Surface::Sheet,
            );
            archviz_bulbs.oriented_box(
                center + rot * Vec3::new(sx, sconce_y + 0.05, wz - side_z * 0.10),
                Vec3::new(0.10, 0.14, 0.10),
                rot,
                warm_glow,
            );
        }
    }
}

/// Render a dressed-limestone & granite-cobble exterior terrace apron for rotated urban interiors
/// (`OakAndBrassTavern` & peers) using existing startup-core full-PBR stone/sett materials
/// (`Surface::TowerDressedStone`, `Surface::ResidentialLimestone`, `Surface::ParkSetts`, `0` new
/// untextured `StandardMaterial`s for `G6`) with crisp perimeter kerb coping, corner keystones,
/// inset cobble border band, modular limestone ashlar bays, and building threshold sill step.
#[allow(clippy::too_many_arguments)]
fn emit_rotated_patio_apron(
    batch: &mut Batch,
    p_obb: worldgen::OrientedBox,
    building_center_world: [f64; 2],
    ox: f64,
    oz: f64,
    p_min_ty: f32,
    p_max_ty: f32,
    is_tavern: bool,
    lod: Lod,
) {
    let px = (p_obb.center[0] - ox) as f32;
    let pz = (p_obb.center[1] - oz) as f32;
    let p_top_y = p_max_ty + 0.10;
    let p_bot_y = (p_min_ty - 0.38).min(p_top_y - 0.18);
    let p_thick = (p_top_y - p_bot_y).clamp(0.18, 5.0);
    let prot = Quat::from_rotation_y(-(p_obb.angle_rad as f32));
    let phx = (p_obb.half_extents[0] as f32).max(0.8);
    let phz = (p_obb.half_extents[1] as f32).max(0.6);
    let base_c = Vec3::new(px, p_top_y, pz);

    // Determine which local Z side abuts the building facade (`+1.0` or `-1.0`).
    let dx_b = building_center_world[0] - p_obb.center[0];
    let dz_b = building_center_world[1] - p_obb.center[1];
    let local_bz = -dx_b * p_obb.angle_rad.sin() + dz_b * p_obb.angle_rad.cos();
    let bldg_sign: f32 = if local_bz >= 0.0 { 1.0 } else { -1.0 };
    let outer_sign: f32 = -bldg_sign;

    let field_base = if is_tavern {
        color([0.63, 0.59, 0.53], 1.0)
    } else {
        color([0.59, 0.58, 0.54], 1.0)
    };
    let kerb_limestone = if is_tavern {
        color([0.76, 0.72, 0.64], 1.0)
    } else {
        color([0.72, 0.70, 0.65], 1.0)
    };
    let sill_limestone = color([0.80, 0.76, 0.68], 1.0);
    let cobble_band = color([0.44, 0.45, 0.48], 1.0);
    let keystone_granite = color([0.38, 0.40, 0.44], 1.0);

    // 1. Grounded dressed-stone plinth deck descending cleanly into hillside terrain.
    draw_box_projected(
        batch,
        Vec3::new(px, p_top_y - p_thick * 0.5, pz),
        prot,
        Vec3::new(phx * 2.0, p_thick, phz * 2.0),
        field_base,
        Surface::TowerDressedStone,
    );

    if lod == Lod::Far {
        return;
    }

    // 2. Crisp perimeter dressed-limestone kerb coping (`0.22 m` wide, `+0.016 m` proud reveal)
    //    on the 3 exposed garden/street edges + square granite corner keystones.
    let kerb_w = 0.22_f32.min(phz * 0.22);
    let kerb_h = 0.032_f32;
    let kerb_y = 0.008_f32;
    draw_box_projected(
        batch,
        base_c + prot * Vec3::new(0.0, kerb_y, outer_sign * (phz - kerb_w * 0.5)),
        prot,
        Vec3::new((phx * 2.0 - kerb_w * 2.0).max(0.4), kerb_h, kerb_w),
        kerb_limestone,
        Surface::ResidentialLimestone,
    );
    for sx in [-1.0_f32, 1.0] {
        draw_box_projected(
            batch,
            base_c + prot * Vec3::new(sx * (phx - kerb_w * 0.5), kerb_y, 0.0),
            prot,
            Vec3::new(kerb_w, kerb_h, (phz * 2.0 - kerb_w * 2.0).max(0.4)),
            kerb_limestone,
            Surface::ResidentialLimestone,
        );
        for sz in [-1.0_f32, 1.0] {
            draw_box_projected(
                batch,
                base_c
                    + prot
                        * Vec3::new(
                            sx * (phx - kerb_w * 0.5),
                            kerb_y + 0.003,
                            sz * (phz - kerb_w * 0.5),
                        ),
                prot,
                Vec3::new(kerb_w + 0.03, kerb_h + 0.006, kerb_w + 0.03),
                keystone_granite,
                Surface::ParkSetts,
            );
        }
    }

    // 3. Raised dressed-limestone entrance threshold sill running along the building wall base.
    let sill_d = 0.34_f32.min(phz * 0.30);
    draw_box_projected(
        batch,
        base_c + prot * Vec3::new(0.0, 0.012, bldg_sign * (phz - sill_d * 0.5)),
        prot,
        Vec3::new((phx * 2.0 - kerb_w * 2.0).max(0.6), 0.036, sill_d),
        sill_limestone,
        Surface::ResidentialLimestone,
    );

    if lod != Lod::Near {
        return;
    }

    // 4. Inset granite cobble-sett border band (`Surface::ParkSetts`) framing the stone terrace.
    let cobble_w = 0.30_f32.min(phz * 0.24);
    let inner_hx = (phx - kerb_w - cobble_w).max(0.4);
    let inner_z_outer = outer_sign * (phz - kerb_w - cobble_w * 0.5);
    let inner_z_lo = -phz + kerb_w;
    let inner_z_hi = phz - sill_d;
    let side_span_z = (inner_z_hi - inner_z_lo).max(0.3);
    let side_mid_z = 0.5 * (inner_z_lo + inner_z_hi);
    draw_box_projected(
        batch,
        base_c + prot * Vec3::new(0.0, 0.004, inner_z_outer),
        prot,
        Vec3::new((phx * 2.0 - kerb_w * 2.0).max(0.4), 0.010, cobble_w),
        cobble_band,
        Surface::ParkSetts,
    );
    for sx in [-1.0_f32, 1.0] {
        draw_box_projected(
            batch,
            base_c + prot * Vec3::new(sx * (phx - kerb_w - cobble_w * 0.5), 0.004, side_mid_z),
            prot,
            Vec3::new(cobble_w, 0.010, side_span_z),
            cobble_band,
            Surface::ParkSetts,
        );
    }

    // 5. Modular dressed-limestone flagstone paving bays with subtle natural stone variation and
    //    crisp cobble-sett accent runner (zero flat broom-concrete slap-on look).
    let field_z0 = if bldg_sign > 0.0 {
        -phz + kerb_w + cobble_w
    } else {
        -phz + sill_d
    };
    let field_z1 = if bldg_sign > 0.0 {
        phz - sill_d
    } else {
        phz - kerb_w - cobble_w
    };
    let field_d = field_z1 - field_z0;
    let field_w = inner_hx * 2.0;
    if field_w > 0.6 && field_d > 0.45 {
        let cols = (field_w / 1.45).round().clamp(3.0, 10.0) as usize;
        let rows = (field_d / 1.15).round().clamp(2.0, 4.0) as usize;
        let gap = 0.032_f32;
        let bay_w = (field_w - gap * (cols as f32 + 1.0)) / cols as f32;
        let bay_d = (field_d - gap * (rows as f32 + 1.0)) / rows as f32;
        let stone_a = if is_tavern {
            color([0.68, 0.64, 0.57], 1.0)
        } else {
            color([0.64, 0.63, 0.59], 1.0)
        };
        let stone_b = if is_tavern {
            color([0.61, 0.57, 0.51], 1.0)
        } else {
            color([0.58, 0.57, 0.53], 1.0)
        };
        if bay_w > 0.25 && bay_d > 0.22 {
            // Recessed mortar bed in dark granite setts beneath modular stone flagstones.
            draw_box_projected(
                batch,
                base_c + prot * Vec3::new(0.0, 0.002, 0.5 * (field_z0 + field_z1)),
                prot,
                Vec3::new(field_w, 0.006, field_d),
                keystone_granite,
                Surface::ParkSetts,
            );
            for r in 0..rows {
                let cz = field_z0 + gap + bay_d * (r as f32 + 0.5) + gap * r as f32;
                for c in 0..cols {
                    let cx = -inner_hx + gap + bay_w * (c as f32 + 0.5) + gap * c as f32;
                    let alt = ((r + c) & 1) == 0;
                    draw_box_projected(
                        batch,
                        base_c + prot * Vec3::new(cx, 0.007, cz),
                        prot,
                        Vec3::new(bay_w, 0.010, bay_d),
                        if alt { stone_a } else { stone_b },
                        Surface::TowerDressedStone,
                    );
                }
            }
        }
    }
}

/// Render `Q-011` outer rural spline lanes, `Q-010`/`Q-013` default-town `1`-draw `1,248`-SKU
/// shop/home/civic interior cutaways & XPBD cloth awnings, `Q-022` 6 bespoke weathered rural GLB
/// props, `48` 4-season `OuterRuralCropPlot`s, and `TimberBarn` `+3.20 m` walkable hayloft
/// mezzanines with split mortised guardrails & `level 0 <-> level 1` ladder links.
pub(super) fn emit_q011_spline_and_rural_interiors(
    geom: &mut ChunkGeometry,
    pieces: &mut Vec<super::chunk::BuiltPiece>,
    world: &Sandbox,
    region: &RegionalWorld,
    coord: ChunkCoord,
    lod: Lod,
    has_live: bool,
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

    // 1. Graded country gravel & crushed-limestone spline lanes (`<= 8.0%` slope), subdivided to
    //    `<= 1.5 m` slope-pitched segments with full terrain skirts so grass never pokes through (`D1`).
    let gravel_tint = color([0.70, 0.66, 0.58], 1.0);
    let verge_tint = color([0.56, 0.52, 0.45], 1.0);
    for lane in &batch_view.rural_lanes {
        push_sid(lane.settlement_id);
        let lane_w = (lane.curb.half_width_m * 2.0).max(3.2);
        let road_datum = worldgen::regional::nav_topology::NON_GRID_ROAD_SURFACE_OFFSET_M;
        for pair in lane.samples.windows(2) {
            let s0 = pair[0];
            let s1 = pair[1];
            let full_dx = s1.pos[0] - s0.pos[0];
            let full_dz = s1.pos[2] - s0.pos[2];
            let full_len = full_dx.hypot(full_dz);
            if full_len < 0.05 {
                continue;
            }
            let dir_x = full_dx / full_len;
            let dir_z = full_dz / full_len;
            let perp_x = -dir_z;
            let perp_z = dir_x;
            let subs = (full_len / 1.5).ceil().max(1.0) as usize;
            let sub_len = (full_len / subs as f64) as f32;
            let base_rot = Quat::from_rotation_y(-(full_dz as f32).atan2(full_dx as f32));
            for si in 0..subs {
                let t0 = si as f64 / subs as f64;
                let t1 = (si + 1) as f64 / subs as f64;
                let tm = 0.5 * (t0 + t1);
                let ax = s0.pos[0] + full_dx * t0;
                let az = s0.pos[2] + full_dz * t0;
                let bx = s0.pos[0] + full_dx * t1;
                let bz = s0.pos[2] + full_dz * t1;
                let mx = s0.pos[0] + full_dx * tm;
                let mz = s0.pos[2] + full_dz * tm;
                if Point::new(mx.floor() as i32, mz.floor() as i32).chunk() != coord {
                    continue;
                }
                let y0 = sample_terrain_y(ax, az);
                let y1 = sample_terrain_y(bx, bz);
                let mut min_ty = y0.min(y1);
                let mut max_ty = y0.max(y1);
                let lat_probe = f64::from(lane_w * 0.5 + 0.30);
                for (px, pz) in [(ax, az), (bx, bz), (mx, mz)] {
                    for sgn in [-1.0_f64, 1.0] {
                        let ty = sample_terrain_y(
                            px + perp_x * lat_probe * sgn,
                            pz + perp_z * lat_probe * sgn,
                        );
                        min_ty = min_ty.min(ty);
                        max_ty = max_ty.max(ty);
                    }
                }
                let pitch = (y1 - y0).atan2(sub_len.max(0.25)).clamp(-0.35, 0.35);
                let seg_rot = base_rot * Quat::from_rotation_z(pitch);
                let top_y = (0.5 * (y0 + y1)).max(max_ty - 0.04) + road_datum + 0.032;
                let thick = (top_y - (min_ty - 0.28)).clamp(0.14, 2.2);
                let lx = (mx - ox) as f32;
                let lz = (mz - oz) as f32;
                if lod != Lod::Far {
                    draw_box_projected(
                        &mut geom.foundation,
                        Vec3::new(lx, top_y - 0.012 - thick * 0.5, lz),
                        seg_rot,
                        Vec3::new(sub_len + 0.24, thick, lane_w + 0.64),
                        verge_tint,
                        Surface::TowerDressedStone,
                    );
                }
                draw_box_projected(
                    &mut geom.foundation,
                    Vec3::new(lx, top_y - thick * 0.5, lz),
                    seg_rot,
                    Vec3::new(sub_len + 0.20, thick, lane_w),
                    gravel_tint,
                    Surface::Concrete,
                );
                if lod != Lod::Far {
                    let u_mid = s0.u_along_m + (s1.u_along_m - s0.u_along_m) * tm as f32;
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
                                let band_center = Vec3::new(lx, top_y + 0.004, lz)
                                    + seg_rot * Vec3::new(0.0, 0.0, lat);
                                draw_box_projected(
                                    &mut geom.foundation,
                                    band_center,
                                    seg_rot,
                                    Vec3::new(
                                        sub_len + 0.14,
                                        0.012,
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
            let (p_min_ty, p_max_ty) = sample_obb_relief(p_obb);
            let is_tavern = urb.archetype == worldgen::RotatedInteriorArchetype::OakAndBrassTavern;
            emit_rotated_patio_apron(
                &mut geom.foundation,
                p_obb,
                urb.frame.obb.center,
                ox,
                oz,
                p_min_ty,
                p_max_ty,
                is_tavern,
                lod,
            );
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
                color([0.24, 0.26, 0.29], 1.0),
                Surface::ResidentialLimestone,
            );
            let (wall_tint, wall_surf, roof_tint, roof_surf) = match urb.archetype {
                worldgen::RotatedInteriorArchetype::OakAndBrassTavern => (
                    color([0.66, 0.42, 0.31], 1.0),
                    Surface::StripBrick,
                    color([0.46, 0.28, 0.22], 1.0),
                    Surface::RoofTile,
                ),
                worldgen::RotatedInteriorArchetype::CornerBistroCafe => (
                    color([0.84, 0.78, 0.66], 1.0),
                    Surface::ResidentialLimestone,
                    color([0.44, 0.29, 0.24], 1.0),
                    Surface::RoofTile,
                ),
                worldgen::RotatedInteriorArchetype::ArtisanAtelierShop => (
                    color([0.58, 0.65, 0.61], 1.0),
                    Surface::AuditoriumPlaster,
                    color([0.33, 0.37, 0.40], 1.0),
                    Surface::Sheet,
                ),
                worldgen::RotatedInteriorArchetype::CourtyardTownhouse => (
                    color([0.79, 0.71, 0.58], 1.0),
                    Surface::Siding,
                    color([0.31, 0.33, 0.37], 1.0),
                    Surface::Slate,
                ),
                worldgen::RotatedInteriorArchetype::CivicGalleryHall => (
                    color([0.86, 0.82, 0.73], 1.0),
                    Surface::TowerDressedStone,
                    color([0.29, 0.34, 0.38], 1.0),
                    Surface::Slate,
                ),
            };
            let cols = urb.grid_cols.max(1);
            let rows = urb.grid_rows.max(1);
            let cell_w = (hw * 2.0) / cols as f32;
            let cell_d = (hd * 2.0) / rows as f32;
            let part_tint = color([0.90, 0.86, 0.78], 1.0);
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
            let mut rot_cutaway_batch = Batch::default();
            let mut rot_archviz_batch = Batch::default();
            let mut rot_archviz_bulbs = Batch::default();
            let mut rot_light_positions: Vec<Vec3> = Vec::with_capacity(4);
            let is_tavern = urb.archetype == worldgen::RotatedInteriorArchetype::OakAndBrassTavern;
            for cell in &urb.cells {
                let cell_c = Vec3::new(
                    (cell.world_center[0] - ox) as f32,
                    0.0,
                    (cell.world_center[1] - oz) as f32,
                );
                let checker = ((cell.local_x + cell.local_z) & 1) == 0;
                let (fl_tint, fl_surf) = if is_tavern {
                    match cell.room {
                        worldgen::RoomKind::Living | worldgen::RoomKind::Retail => {
                            // Crisp alternating warm honey-oak & toasted-amber herringbone parquet.
                            if checker {
                                (color([0.70, 0.50, 0.29], 1.0), Surface::LivingParquet)
                            } else {
                                (color([0.58, 0.40, 0.22], 1.0), Surface::LibraryReadingOak)
                            }
                        }
                        worldgen::RoomKind::Circulation => {
                            // Warm oiled-walnut aisle runner contrasting against parquet bays.
                            (color([0.46, 0.31, 0.18], 1.0), Surface::UpperBoards)
                        }
                        worldgen::RoomKind::Kitchen => {
                            (color([0.56, 0.38, 0.29], 1.0), Surface::KitchenQuarry)
                        }
                        _ => (color([0.50, 0.46, 0.41], 1.0), Surface::Terrazzo),
                    }
                } else {
                    match cell.room {
                        worldgen::RoomKind::Retail => {
                            (color([0.62, 0.44, 0.27], 1.0), Surface::LivingParquet)
                        }
                        worldgen::RoomKind::Living | worldgen::RoomKind::Rest => {
                            (color([0.66, 0.49, 0.32], 1.0), Surface::UpperBoards)
                        }
                        worldgen::RoomKind::Kitchen => {
                            (color([0.66, 0.44, 0.34], 1.0), Surface::KitchenQuarry)
                        }
                        _ => (color([0.78, 0.73, 0.64], 1.0), Surface::Terrazzo),
                    }
                };
                emit_rotated_interior_cell_dual_mode(
                    &mut geom.foundation,
                    &mut rot_cutaway_batch,
                    &mut rot_archviz_batch,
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
            emit_rotated_interior_archviz_roof_and_lights(
                &mut rot_archviz_batch,
                &mut rot_archviz_bulbs,
                &mut rot_light_positions,
                center,
                rot,
                floor_y,
                hw,
                hd,
                wall_tint,
                wall_surf,
                roof_tint,
                roof_surf,
                urb.id,
            );
            if rot_cutaway_batch.has_any_content() {
                rot_cutaway_batch.prebuild(has_live, origin);
                pieces.push(super::chunk::BuiltPiece::RotatedInteriorCutaway {
                    batch: Box::new(rot_cutaway_batch),
                });
            }
            if rot_archviz_batch.has_any_content() {
                rot_archviz_batch.prebuild(has_live, origin);
                if rot_archviz_bulbs.has_geometry() {
                    rot_archviz_bulbs.prebuild(false, origin);
                }
                pieces.push(super::chunk::BuiltPiece::RotatedInteriorArchViz {
                    batch: Box::new(rot_archviz_batch),
                    lamp_bulbs: Box::new(rot_archviz_bulbs),
                    light_positions: rot_light_positions,
                });
            }
            let fy = floor_y + 0.05;
            let hero_dining_cell = matches!(
                urb.archetype,
                worldgen::RotatedInteriorArchetype::OakAndBrassTavern
                    | worldgen::RotatedInteriorArchetype::CourtyardTownhouse
            )
            .then(|| {
                urb.cells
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
                    })
            })
            .flatten();
            let hero_table_xz = hero_dining_cell.map(|dc| {
                Vec2::new(
                    (dc.world_center[0] - ox) as f32,
                    (dc.world_center[1] - oz) as f32,
                )
            });
            for fix in &urb.fixtures {
                // Keep the exterior sidewalk/patio apron clear of stray display counter boxes!
                if should_skip_rotated_exterior_fixture(fix.role) {
                    continue;
                }
                let fc = Vec3::new(
                    (fix.world_pos[0] - ox) as f32,
                    fy,
                    (fix.world_pos[1] - oz) as f32,
                );
                if fix.role.starts_with("tavern_dining_table")
                    && hero_table_xz
                        .is_some_and(|ht| Vec2::new(fc.x, fc.z).distance_squared(ht) < 1.85 * 1.85)
                {
                    continue;
                }
                let frot = Quat::from_rotation_y(-(fix.world_yaw_rad as f32));
                emit_q011_rural_fixture(&mut geom.foundation, fc, frot, fix.role);
            }
            // `v53` Priority `2` (`T3`) + `D4`: Bespoke 4-course CC0 dining tableware GLBs atop a
            // varnished walnut tavern table with open 4-legged upholstered dining chairs giving full
            // calf/knee legroom and flared skirt/coat backrest clearance around diners at `±0.66 m`!
            if let Some(dc) = hero_dining_cell {
                let t_center = Vec3::new(
                    (dc.world_center[0] - ox) as f32,
                    fy,
                    (dc.world_center[1] - oz) as f32,
                );
                let walnut_top = color([0.48, 0.29, 0.16], 1.0);
                let walnut_frame = color([0.36, 0.21, 0.12], 1.0);
                let seat_pad = color([0.58, 0.20, 0.17], 1.0);
                let brass = color([0.86, 0.70, 0.34], 1.0);
                // Woven burgundy-and-ochre heritage wool area rug grounding the dining group.
                if is_tavern {
                    draw_box_projected(
                        &mut geom.foundation,
                        t_center + Vec3::Y * 0.004,
                        rot,
                        Vec3::new(3.05, 0.008, 2.55),
                        color([0.38, 0.15, 0.14], 1.0),
                        Surface::CinemaCloth,
                    );
                    draw_box_projected(
                        &mut geom.foundation,
                        t_center + Vec3::Y * 0.006,
                        rot,
                        Vec3::new(2.72, 0.006, 2.22),
                        color([0.50, 0.23, 0.16], 1.0),
                        Surface::CinemaCloth,
                    );
                }
                // Rich varnished oak/walnut tabletop + recessed apron rails (full under-table legroom).
                draw_box_projected(
                    &mut geom.foundation,
                    t_center + Vec3::Y * 0.765,
                    rot,
                    Vec3::new(1.88, 0.058, 1.02),
                    walnut_top,
                    Surface::LibraryReadingOak,
                );
                draw_box_projected(
                    &mut geom.foundation,
                    t_center + Vec3::Y * 0.705,
                    rot,
                    Vec3::new(1.62, 0.062, 0.80),
                    walnut_frame,
                    Surface::DoorTimber,
                );
                for (lx, lz) in [
                    (-0.82_f32, -0.42_f32),
                    (0.82, -0.42),
                    (-0.82, 0.42),
                    (0.82, 0.42),
                ] {
                    draw_box_projected(
                        &mut geom.foundation,
                        t_center + rot * Vec3::new(lx, 0.365, lz),
                        rot,
                        Vec3::new(0.068, 0.73, 0.068),
                        walnut_frame,
                        Surface::DoorTimber,
                    );
                    draw_box_projected(
                        &mut geom.foundation,
                        t_center + rot * Vec3::new(lx, 0.045, lz),
                        rot,
                        Vec3::new(0.074, 0.07, 0.074),
                        brass,
                        Surface::Sheet,
                    );
                }
                // Open 4-legged walnut tavern chairs with burgundy leather cushions & slatted
                // backs shifted to `cz_s = ±0.76`, `back_z = ±0.96` so diners seated at `±0.66`
                // have zero calf/leg/skirt clipping through chair bases or backrests.
                for (cx_s, cz_s, back_z) in [
                    (-0.48_f32, -0.76_f32, -0.96_f32),
                    (0.48, -0.76, -0.96),
                    (-0.48, 0.76, 0.96),
                    (0.48, 0.76, 0.96),
                ] {
                    // Upholstered leather/velvet seat cushion (`top = 0.443 m` under thighs).
                    draw_box_projected(
                        &mut geom.foundation,
                        t_center + rot * Vec3::new(cx_s, 0.415, cz_s),
                        rot,
                        Vec3::new(0.42, 0.056, 0.40),
                        seat_pad,
                        Surface::CinemaCloth,
                    );
                    // Thin walnut seat apron rail underneath cushion (open air below `y = 0.356`).
                    draw_box_projected(
                        &mut geom.foundation,
                        t_center + rot * Vec3::new(cx_s, 0.372, cz_s),
                        rot,
                        Vec3::new(0.40, 0.032, 0.38),
                        walnut_frame,
                        Surface::DoorTimber,
                    );
                    // 4 slender corner chair legs + side stretchers (zero central solid cube!).
                    for (dlx, dlz) in [
                        (-0.175_f32, -0.165_f32),
                        (0.175, -0.165),
                        (-0.175, 0.165),
                        (0.175, 0.165),
                    ] {
                        draw_box_projected(
                            &mut geom.foundation,
                            t_center + rot * Vec3::new(cx_s + dlx, 0.19, cz_s + dlz),
                            rot,
                            Vec3::new(0.044, 0.38, 0.044),
                            walnut_frame,
                            Surface::DoorTimber,
                        );
                    }
                    for side_x in [-0.175_f32, 0.175] {
                        draw_box_projected(
                            &mut geom.foundation,
                            t_center + rot * Vec3::new(cx_s + side_x, 0.14, cz_s),
                            rot,
                            Vec3::new(0.028, 0.028, 0.32),
                            walnut_frame,
                            Surface::DoorTimber,
                        );
                    }
                    // Open slatted walnut backrest at `back_z = ±0.96` (`+12 cm` extra coat clearance).
                    for sx in [-0.175_f32, 0.175] {
                        draw_box_projected(
                            &mut geom.foundation,
                            t_center + rot * Vec3::new(cx_s + sx, 0.67, back_z),
                            rot,
                            Vec3::new(0.046, 0.56, 0.046),
                            walnut_frame,
                            Surface::DoorTimber,
                        );
                    }
                    draw_box_projected(
                        &mut geom.foundation,
                        t_center + rot * Vec3::new(cx_s, 0.92, back_z),
                        rot,
                        Vec3::new(0.42, 0.085, 0.048),
                        walnut_top,
                        Surface::LibraryReadingOak,
                    );
                    draw_box_projected(
                        &mut geom.foundation,
                        t_center + rot * Vec3::new(cx_s, 0.965, back_z),
                        rot,
                        Vec3::new(0.32, 0.016, 0.022),
                        brass,
                        Surface::Sheet,
                    );
                    for spx in [-0.10_f32, 0.0, 0.10] {
                        draw_box_projected(
                            &mut geom.foundation,
                            t_center + rot * Vec3::new(cx_s + spx, 0.66, back_z),
                            rot,
                            Vec3::new(0.036, 0.42, 0.028),
                            walnut_frame,
                            Surface::DoorTimber,
                        );
                    }
                }
                let top_y = fy + 0.794;
                let center_glb =
                    if urb.archetype == worldgen::RotatedInteriorArchetype::OakAndBrassTavern {
                        "kits/models/dining_copper_soup_tureen.glb"
                    } else {
                        "kits/models/dining_artisan_pastry_stand.glb"
                    };
                geom.outdoor_imports.push(ImportedFixture {
                    path: center_glb,
                    pose: Transform::from_translation(
                        t_center + rot * Vec3::new(-0.14, 0.794, 0.0),
                    )
                    .with_rotation(rot),
                });
                geom.outdoor_imports.push(ImportedFixture {
                    path: "kits/models/dining_carafe_and_teacups.glb",
                    pose: Transform::from_translation(
                        t_center + rot * Vec3::new(0.26, 0.794, 0.02),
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

    // Standalone `CivicInterior` (`0xC171_C001`) dollhouse cutaway (ISO) + full ArchViz enclosure.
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
                    Surface::Terrazzo,
                );
                // Slim `0.22 m` perimeter dressed-stone walls: charcoal-black LINDEN poché caps
                // with stepped back/front heights in ISO, full enclosure in ArchViz.
                let wt = color([0.85, 0.81, 0.72], 1.0);
                let cp = color(LINDEN_POCHE_RGB, 1.0);
                let sk = color([0.36, 0.23, 0.14], 1.0);
                let civ_t = sb.wall_spec().exterior_wall_thickness_m.clamp(0.18, 0.22);
                let mut civ_cut = Batch::default();
                let mut civ_av = Batch::default();
                let mut civ_bulbs = Batch::default();
                let mut civ_lights: Vec<Vec3> = Vec::with_capacity(4);
                let up_h = ROTATED_ARCHVIZ_WALL_H - 0.86 + 0.04;
                for (wpos, wsz, is_back) in [
                    (
                        Vec3::new(0.0, 0.50, 4.89),
                        Vec3::new(13.9, 0.88, civ_t),
                        false,
                    ),
                    (
                        Vec3::new(-6.89, 0.50, 0.0),
                        Vec3::new(civ_t, 0.88, 9.9 - civ_t * 2.0 - 0.04),
                        true,
                    ),
                    (
                        Vec3::new(6.89, 0.50, 0.0),
                        Vec3::new(civ_t, 0.88, 9.9 - civ_t * 2.0 - 0.04),
                        false,
                    ),
                    (
                        Vec3::new(-4.45, 0.50, -4.89),
                        Vec3::new(4.9, 0.88, civ_t),
                        true,
                    ),
                    (
                        Vec3::new(4.45, 0.50, -4.89),
                        Vec3::new(4.9, 0.88, civ_t),
                        true,
                    ),
                ] {
                    let iso_h = if is_back { 1.44_f32 } else { 0.94_f32 };
                    let iso_ext = (iso_h - 0.88).max(0.04);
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
                        Vec3::new((wsz.x - 0.02).max(0.12), 0.11, (wsz.z - 0.02).max(0.12)),
                        sk,
                        Surface::DoorTimber,
                    );
                    draw_box_projected(
                        &mut civ_cut,
                        center
                            + Vec3::Y * (floor_y + 0.06 + 0.88 + iso_ext * 0.5)
                            + Vec3::new(wpos.x, 0.0, wpos.z),
                        Quat::IDENTITY,
                        Vec3::new(wsz.x, iso_ext, wsz.z),
                        wt,
                        Surface::TowerDressedStone,
                    );
                    draw_box_projected(
                        &mut civ_cut,
                        center
                            + Vec3::Y * (floor_y + 0.06 + iso_h + 0.028)
                            + Vec3::new(wpos.x, 0.0, wpos.z),
                        Quat::IDENTITY,
                        Vec3::new(wsz.x + 0.024, 0.056, wsz.z + 0.024),
                        cp,
                        LINDEN_POCHE_SURFACE,
                    );
                    draw_box_projected(
                        &mut civ_av,
                        center
                            + Vec3::Y * (floor_y + 0.05 + 0.86 + up_h * 0.5)
                            + Vec3::new(wpos.x, 0.0, wpos.z),
                        Quat::IDENTITY,
                        Vec3::new(wsz.x, up_h, wsz.z),
                        wt,
                        Surface::TowerDressedStone,
                    );
                }
                // Door portal lintel over the `-Z` front entrance (`x ∈ [-2.0..2.0]`).
                draw_box_projected(
                    &mut civ_av,
                    center + Vec3::new(0.0, floor_y + 0.05 + 2.86, -4.89),
                    Quat::IDENTITY,
                    Vec3::new(4.10, 1.18, civ_t),
                    wt,
                    Surface::TowerDressedStone,
                );
                emit_rotated_interior_archviz_roof_and_lights(
                    &mut civ_av,
                    &mut civ_bulbs,
                    &mut civ_lights,
                    center,
                    Quat::IDENTITY,
                    floor_y,
                    7.0,
                    5.0,
                    wt,
                    Surface::TowerDressedStone,
                    color([0.30, 0.35, 0.39], 1.0),
                    Surface::Slate,
                    sb.building_id,
                );
                civ_cut.prebuild(has_live, origin);
                pieces.push(super::chunk::BuiltPiece::RotatedInteriorCutaway {
                    batch: Box::new(civ_cut),
                });
                civ_av.prebuild(has_live, origin);
                if civ_bulbs.has_geometry() {
                    civ_bulbs.prebuild(false, origin);
                }
                pieces.push(super::chunk::BuiltPiece::RotatedInteriorArchViz {
                    batch: Box::new(civ_av),
                    lamp_bulbs: Box::new(civ_bulbs),
                    light_positions: civ_lights,
                });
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
            // Front threshold step aligned to `portal.world_socket` (`0.000 mm` socket tolerance),
            // skirted solidly down to `min_corner_ground_y - 0.38 m` so sloped entries never float.
            let sx = (plan.portal.sidewalk_socket[0] - ox) as f32;
            let sz = (plan.portal.sidewalk_socket[1] - oz) as f32;
            let step_top = base_y + deck_h * 0.56 + 0.03;
            let step_min_ty = [
                sample_terrain_y(
                    plan.portal.sidewalk_socket[0],
                    plan.portal.sidewalk_socket[1],
                ),
                sample_terrain_y(
                    plan.portal.sidewalk_socket[0] - 0.9,
                    plan.portal.sidewalk_socket[1] - 0.35,
                ),
                sample_terrain_y(
                    plan.portal.sidewalk_socket[0] + 0.9,
                    plan.portal.sidewalk_socket[1] + 0.35,
                ),
            ]
            .into_iter()
            .fold(min_ty, f32::min);
            let step_h = (step_top - (step_min_ty - 0.38)).clamp(deck_h * 0.56 + 0.06, 4.0);
            draw_box_projected(
                &mut geom.foundation,
                Vec3::new(sx, step_top - step_h * 0.5, sz),
                prot,
                Vec3::new(1.85, step_h, 0.68),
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

        // Conserved `AgriculturalCustodySocket` loading dock & stage-specific cargo props,
        // with a solid fieldstone masonry foundation skirt down to `min_corner_ground_y - 0.38 m`.
        if lod != Lod::Far {
            let dock_x = (plan.ag_socket.world_dock_socket[0] - ox) as f32;
            let dock_z = (plan.ag_socket.world_dock_socket[1] - oz) as f32;
            let dock_c = Vec3::new(dock_x, base_y, dock_z);
            let dock_min_ty = [
                sample_terrain_y(
                    plan.ag_socket.world_dock_socket[0] - 0.78,
                    plan.ag_socket.world_dock_socket[1] - 0.58,
                ),
                sample_terrain_y(
                    plan.ag_socket.world_dock_socket[0] + 0.78,
                    plan.ag_socket.world_dock_socket[1] - 0.58,
                ),
                sample_terrain_y(
                    plan.ag_socket.world_dock_socket[0] - 0.78,
                    plan.ag_socket.world_dock_socket[1] + 0.58,
                ),
                sample_terrain_y(
                    plan.ag_socket.world_dock_socket[0] + 0.78,
                    plan.ag_socket.world_dock_socket[1] + 0.58,
                ),
            ]
            .into_iter()
            .fold(min_ty, f32::min);
            draw_box_projected(
                &mut geom.foundation,
                dock_c + Vec3::Y * 0.14,
                rot,
                Vec3::new(1.56, 0.12, 1.16),
                color([0.56, 0.43, 0.29], 1.0),
                Surface::DoorTimber,
            );
            let dock_skirt_top = base_y + 0.08;
            let dock_skirt_h = (dock_skirt_top - (dock_min_ty - 0.38)).clamp(0.14, 4.0);
            draw_box_projected(
                &mut geom.foundation,
                Vec3::new(dock_x, dock_skirt_top - dock_skirt_h * 0.5, dock_z),
                rot,
                Vec3::new(1.50, dock_skirt_h, 1.10),
                color([0.58, 0.56, 0.52], 1.0),
                Surface::TowerDressedStone,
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
                // Deep `0.18 m` recessed rural casement windows with timber jamb reveals, dark soffit,
                // sloped projecting stone/timber sill + shadow drip, cross mullions & `Surface::FacadeGlass`.
                let glass_tint = color([0.22, 0.26, 0.30], 1.0);
                let rural_dark = color([0.11, 0.12, 0.13], 1.0);
                let rural_mullion = mul_tint(trim_tint, 0.88);
                let win_w = 0.96_f32;
                let win_h = 1.06_f32;
                let reveal_d = 0.18_f32;
                let sill_d = reveal_d + 0.055;
                for st_idx in 0..storeys {
                    let wy = floor_y + st_idx as f32 * storey_h + 1.48;
                    for wx_off in [-hw * 0.56, hw * 0.56] {
                        for (wz_face, z_sign) in [(-hd, -1.0_f32), (hd, 1.0_f32)] {
                            let wrot = if z_sign > 0.0 {
                                rot
                            } else {
                                rot * Quat::from_rotation_y(std::f32::consts::PI)
                            };
                            // Left & right dressed jamb reveals (`0.18 m` deep).
                            for js in [-1.0_f32, 1.0] {
                                draw_box_projected(
                                    &mut geom.foundation,
                                    center
                                        + rot
                                            * Vec3::new(
                                                wx_off + js * (win_w * 0.5 + 0.055),
                                                wy,
                                                wz_face + z_sign * (reveal_d * 0.5),
                                            ),
                                    rot,
                                    Vec3::new(0.11, win_h + 0.06, reveal_d),
                                    trim_tint,
                                    Surface::Siding,
                                );
                            }
                            // Dark top soffit shadow overhang & architectural header lintel.
                            draw_box_projected(
                                &mut geom.foundation,
                                center
                                    + rot
                                        * Vec3::new(
                                            wx_off,
                                            wy + win_h * 0.5 - 0.02,
                                            wz_face + z_sign * (reveal_d * 0.5),
                                        ),
                                rot,
                                Vec3::new(win_w + 0.04, 0.055, reveal_d),
                                rural_dark,
                                Surface::DoorTimber,
                            );
                            draw_box_projected(
                                &mut geom.foundation,
                                center
                                    + rot
                                        * Vec3::new(
                                            wx_off,
                                            wy + win_h * 0.5 + 0.095,
                                            wz_face + z_sign * (reveal_d * 0.55 + 0.02),
                                        ),
                                rot,
                                Vec3::new(win_w + 0.28, 0.16, reveal_d + 0.04),
                                trim_tint,
                                Surface::Siding,
                            );
                            // Projecting sloped sill (`+5.5 cm`) + dark under-sill shadow drip.
                            draw_box_projected(
                                &mut geom.foundation,
                                center
                                    + rot
                                        * Vec3::new(
                                            wx_off,
                                            wy - win_h * 0.5 - 0.055,
                                            wz_face + z_sign * (sill_d * 0.5),
                                        ),
                                rot,
                                Vec3::new(win_w + 0.28, 0.10, sill_d),
                                mul_tint(trim_tint, 1.05),
                                Surface::TowerDressedStone,
                            );
                            draw_box_projected(
                                &mut geom.foundation,
                                center
                                    + rot
                                        * Vec3::new(
                                            wx_off,
                                            wy - win_h * 0.5 - 0.118,
                                            wz_face + z_sign * ((reveal_d + 0.02) * 0.5),
                                        ),
                                rot,
                                Vec3::new(win_w + 0.22, 0.032, reveal_d + 0.02),
                                rural_dark,
                                Surface::DoorTimber,
                            );
                            // Recessed sash cross mullions (`0.14 m` behind outer reveal face).
                            draw_box_projected(
                                &mut geom.foundation,
                                center + rot * Vec3::new(wx_off, wy, wz_face + z_sign * 0.040),
                                rot,
                                Vec3::new(0.042, win_h - 0.02, 0.036),
                                rural_mullion,
                                Surface::DoorTimber,
                            );
                            draw_box_projected(
                                &mut geom.foundation,
                                center
                                    + rot
                                        * Vec3::new(
                                            wx_off,
                                            wy + win_h * 0.08,
                                            wz_face + z_sign * 0.040,
                                        ),
                                rot,
                                Vec3::new(win_w - 0.02, 0.042, 0.036),
                                rural_mullion,
                                Surface::DoorTimber,
                            );
                            // Deep recessed parallax `Surface::FacadeGlass` glazing pane.
                            let gp = |u: f32, v: f32| {
                                center
                                    + rot * Vec3::new(wx_off, wy, wz_face + z_sign * 0.018)
                                    + wrot * Vec3::new(u, v, 0.0)
                            };
                            geom.foundation.projected_surface_face_colors(
                                [
                                    gp(-win_w * 0.5, -win_h * 0.5),
                                    gp(win_w * 0.5, -win_h * 0.5),
                                    gp(win_w * 0.5, win_h * 0.5),
                                    gp(-win_w * 0.5, win_h * 0.5),
                                ],
                                [
                                    mul_tint(glass_tint, 0.72),
                                    mul_tint(glass_tint, 0.72),
                                    glass_tint,
                                    glass_tint,
                                ],
                                Surface::FacadeGlass,
                                SurfaceProjection {
                                    origin: gp(-win_w * 0.5, win_h * 0.5),
                                    u: wrot * Vec3::X,
                                    v: Vec3::NEG_Y,
                                },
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
        // `v53` Priority `3` (`T4`) + `D1`: Subdivided terrain-conforming winter snow drifts,
        // cleared `1.20 m` stone footpath trench, snow berms, and surrounding snowfield sheets
        // skirted cleanly to `local_min_ty - 0.35 m` so sloped yards never show floating white slabs!
        let snow_yard = evaluate_active_winter_snow(world, 28.0, plan.id);
        if snow_yard.active {
            let snow_tint = color([0.94, 0.96, 0.99], 1.0);
            let emit_grounded_patch = |batch: &mut Batch,
                                       local_cx: f32,
                                       local_cz: f32,
                                       patch_w: f32,
                                       patch_d: f32,
                                       depth_m: f32,
                                       feather_outer: bool,
                                       tint: Tint,
                                       surface: Surface| {
                let nx = (patch_w / 1.65).ceil().clamp(1.0, 6.0) as usize;
                let nz = (patch_d / 1.65).ceil().clamp(1.0, 6.0) as usize;
                let tw = patch_w / nx as f32;
                let td = patch_d / nz as f32;
                for iz in 0..nz {
                    let fz_norm = if nz > 1 {
                        ((iz as f32 + 0.5) / nz as f32 - 0.5).abs() * 2.0
                    } else {
                        0.0
                    };
                    let lz = local_cz - patch_d * 0.5 + (iz as f32 + 0.5) * td;
                    for ix in 0..nx {
                        let fx_norm = if nx > 1 {
                            ((ix as f32 + 0.5) / nx as f32 - 0.5).abs() * 2.0
                        } else {
                            0.0
                        };
                        let lx = local_cx - patch_w * 0.5 + (ix as f32 + 0.5) * tw;
                        let mut lo = f32::INFINITY;
                        let mut hi = f32::NEG_INFINITY;
                        let mut sum = 0.0_f32;
                        for (ox_s, oz_s) in [
                            (0.0, 0.0),
                            (-tw * 0.48, -td * 0.48),
                            (tw * 0.48, -td * 0.48),
                            (-tw * 0.48, td * 0.48),
                            (tw * 0.48, td * 0.48),
                        ] {
                            let w_off = rot * Vec3::new(lx + ox_s, 0.0, lz + oz_s);
                            let ty = sample_terrain_y(
                                ox + f64::from(cx + w_off.x),
                                oz + f64::from(cz + w_off.z),
                            );
                            lo = lo.min(ty);
                            hi = hi.max(ty);
                            sum += ty;
                        }
                        let avg = sum * 0.2;
                        let edge_scale = if feather_outer {
                            let edge_t = fx_norm.max(fz_norm).clamp(0.0, 1.0);
                            1.0 - 0.55 * edge_t * edge_t
                        } else {
                            1.0
                        };
                        let d_here = (depth_m * edge_scale).max(0.045);
                        let top_y = (avg + d_here).max(hi + 0.025);
                        let bot_y = lo - 0.35;
                        let thick = (top_y - bot_y).clamp(d_here + 0.08, 3.0);
                        draw_box_projected(
                            batch,
                            center + rot * Vec3::new(lx, top_y - thick * 0.5, lz),
                            rot,
                            Vec3::new(tw + 0.05, thick, td + 0.05),
                            tint,
                            surface,
                        );
                    }
                }
            };
            let drift_h = snow_yard.windward_eave_drift_height_m.clamp(0.22, 0.56);
            let drift_l = snow_yard.windward_eave_drift_length_m.clamp(0.85, 1.65);
            for (dx_d, dz_d, dw, dd) in [
                (0.0_f32, hd + drift_l * 0.44, hw * 2.0 + 0.4, drift_l),
                (-hw - drift_l * 0.42, 0.0, drift_l, hd * 2.0 + 0.4),
                (hw + drift_l * 0.36, 0.0, drift_l * 0.85, hd * 1.85),
            ] {
                emit_grounded_patch(
                    &mut geom.foundation,
                    dx_d,
                    dz_d,
                    dw,
                    dd,
                    drift_h * 0.52,
                    true,
                    snow_tint,
                    Surface::UpperLimewash,
                );
                emit_grounded_patch(
                    &mut geom.foundation,
                    dx_d,
                    dz_d,
                    (dw - 0.34).max(0.45),
                    (dd - 0.30).max(0.45),
                    drift_h * 0.78,
                    true,
                    snow_tint,
                    Surface::UpperLimewash,
                );
            }
            // Cleared `1.20 m` stone footpath trench from front portal (`-hd`) out `+5.4 m`
            // flanked by organically beveled, wind-sculpted winter snowbank berms.
            let trench_w = snow_yard.footpath_trench_cleared_width_m.clamp(1.10, 1.40);
            let berm_h = snow_yard.footpath_trench_berm_height_m.clamp(0.20, 0.42);
            let trench_len = 5.4_f32;
            let trench_z = -hd - 2.2 - trench_len * 0.5;
            emit_grounded_patch(
                &mut geom.foundation,
                0.0,
                trench_z,
                trench_w,
                trench_len,
                0.045,
                false,
                color([0.38, 0.36, 0.33], 1.0),
                Surface::TowerDressedStone,
            );
            let sheet_d = snow_yard.ground_snow_depth_m.clamp(0.08, 0.20);
            for side_s in [-1.0_f32, 1.0] {
                emit_beveled_snowbank_berm(
                    &mut geom.foundation,
                    center,
                    rot,
                    side_s,
                    trench_w,
                    trench_z,
                    trench_len + 0.5,
                    berm_h * 0.82,
                    sheet_d,
                    snow_tint,
                    |lx, lz| {
                        let w_off = rot * Vec3::new(lx, 0.0, lz);
                        sample_terrain_y(ox + f64::from(cx + w_off.x), oz + f64::from(cz + w_off.z))
                    },
                );
                // Surrounding snowfield blanket sheets feathered smoothly onto sloped ground,
                // tucked beneath the outer beveled snowbank toe (`+1.20 m`) with zero box ridge.
                emit_grounded_patch(
                    &mut geom.foundation,
                    side_s * (trench_w * 0.5 + 3.60),
                    trench_z + 0.5,
                    5.0,
                    trench_len + 2.8,
                    sheet_d,
                    true,
                    snow_tint,
                    Surface::UpperLimewash,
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
        let supply_venues = world.world_supply_snapshot().venues;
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

            // Modulate shelf facing density with any live `Sandbox` stock containers and
            // live economy venue stock ratio nearby so depleting stock visibly thins shelves.
            let live_fill_scale =
                compute_live_shelf_fill_scale(pwx, pwz, &live_floor_stock, &supply_venues);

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

/// Sculpt an organic, wind-beveled trapezoidal winter snowbank drift ridge flanking one side
/// (`side_s` ∈ `{-1.0, +1.0}`) of the cleared `1.10..1.40 m` homestead footpath trench.
///
/// Uses a 5-station crowned lateral cross-section (soft inner trench toe -> beveled inner bank ->
/// gently crowned wind-sculpted crest -> elongated outer leeward shoulder -> snowfield blend toe)
/// with longitudinally tapered nose/tail end-caps and terrain-grounded `-0.35 m` perimeter skirts
/// reusing `Surface::UpperLimewash` (`0` new untextured `StandardMaterial`s).
#[allow(clippy::too_many_arguments)]
fn emit_beveled_snowbank_berm(
    batch: &mut Batch,
    center: Vec3,
    rot: Quat,
    side_s: f32,
    trench_w: f32,
    trench_z: f32,
    berm_len: f32,
    berm_peak_h: f32,
    outer_sheet_d: f32,
    snow_tint: Tint,
    sample_local_terrain_y: impl Fn(f32, f32) -> f32,
) {
    const NX: usize = 5;
    const NZ: usize = 6;
    // Lateral profile ordered from inner footpath trench edge outward:
    // (offset_from_trench_edge_m, height_fraction, vertex_shade_mul, is_inner_toe)
    const PROFILE: [(f32, f32, f32, bool); NX] = [
        (0.02, 0.16, 0.89, true),
        (0.28, 0.84, 0.96, false),
        (0.52, 1.00, 1.00, false),
        (0.84, 0.72, 0.96, false),
        (1.20, 0.00, 0.90, false),
    ];

    let half_trench = trench_w * 0.5;
    let rx = rot * Vec3::X;
    let rz = rot * Vec3::Z;
    let positive_side = side_s >= 0.0;
    let phase = if positive_side { 0.45_f32 } else { 1.85_f32 };

    // Order lateral stations in strictly ascending local `x` so surface quads always wind +Y CCW.
    let stations: [(f32, f32, f32, bool); NX] = std::array::from_fn(|ix| {
        let (d, h_frac, shade, is_in) = if positive_side {
            PROFILE[ix]
        } else {
            PROFILE[NX - 1 - ix]
        };
        let lx = if positive_side {
            half_trench + d
        } else {
            -(half_trench + d)
        };
        (lx, h_frac, shade, is_in)
    });

    let mut top_pts = [[Vec3::ZERO; NZ + 1]; NX];
    let mut bot_pts = [[Vec3::ZERO; NZ + 1]; NX];
    let mut top_cols = [[snow_tint; NZ + 1]; NX];
    let skirt_bot_col = mul_tint(snow_tint, 0.80);

    for jz in 0..=NZ {
        let v = jz as f32 / NZ as f32;
        let lz = trench_z - berm_len * 0.5 + v * berm_len;
        let end_taper = if jz == 0 || jz == NZ {
            0.24_f32
        } else if jz == 1 || jz == NZ - 1 {
            0.86_f32
        } else {
            1.0_f32
        };
        let undul = 1.0 + 0.10 * (v * std::f32::consts::PI * 2.5 + phase).sin();
        for (ix, &(lx, h_frac, shade, is_in)) in stations.iter().enumerate() {
            let ty = sample_local_terrain_y(lx, lz);
            let min_h = if is_in {
                0.045_f32
            } else {
                outer_sheet_d.max(0.06)
            };
            let h = (berm_peak_h * h_frac * end_taper * undul).max(min_h);
            top_pts[ix][jz] = center + rot * Vec3::new(lx, ty + h, lz);
            bot_pts[ix][jz] = center + rot * Vec3::new(lx, ty - 0.35, lz);
            top_cols[ix][jz] = mul_tint(snow_tint, shade * (0.94 + 0.06 * end_taper));
        }
    }

    // Upper wind-sculpted crowned & beveled slope facets (`+Y` outward CCW winding).
    for ix in 0..(NX - 1) {
        for jz in 0..NZ {
            let p0 = top_pts[ix][jz + 1];
            let p1 = top_pts[ix + 1][jz + 1];
            let p2 = top_pts[ix + 1][jz];
            let p3 = top_pts[ix][jz];
            batch.projected_surface_face_colors(
                [p0, p1, p2, p3],
                [
                    top_cols[ix][jz + 1],
                    top_cols[ix + 1][jz + 1],
                    top_cols[ix + 1][jz],
                    top_cols[ix][jz],
                ],
                Surface::UpperLimewash,
                SurfaceProjection {
                    origin: p0,
                    u: rx,
                    v: rz,
                },
            );
        }
    }

    // Terrain-grounded perimeter skirts (`-0.35 m` below local DEM) on all 4 boundary edges.
    for jz in 0..NZ {
        // Left edge (`-rx` outward)
        let p0 = bot_pts[0][jz];
        batch.projected_surface_face_colors(
            [p0, bot_pts[0][jz + 1], top_pts[0][jz + 1], top_pts[0][jz]],
            [
                skirt_bot_col,
                skirt_bot_col,
                top_cols[0][jz + 1],
                top_cols[0][jz],
            ],
            Surface::UpperLimewash,
            SurfaceProjection {
                origin: p0,
                u: rz,
                v: Vec3::NEG_Y,
            },
        );
        // Right edge (`+rx` outward)
        let r0 = bot_pts[NX - 1][jz + 1];
        batch.projected_surface_face_colors(
            [
                r0,
                bot_pts[NX - 1][jz],
                top_pts[NX - 1][jz],
                top_pts[NX - 1][jz + 1],
            ],
            [
                skirt_bot_col,
                skirt_bot_col,
                top_cols[NX - 1][jz],
                top_cols[NX - 1][jz + 1],
            ],
            Surface::UpperLimewash,
            SurfaceProjection {
                origin: r0,
                u: -rz,
                v: Vec3::NEG_Y,
            },
        );
    }
    for ix in 0..(NX - 1) {
        // Near tapered end cap (`-rz` outward)
        let n0 = bot_pts[ix + 1][0];
        batch.projected_surface_face_colors(
            [n0, bot_pts[ix][0], top_pts[ix][0], top_pts[ix + 1][0]],
            [
                skirt_bot_col,
                skirt_bot_col,
                top_cols[ix][0],
                top_cols[ix + 1][0],
            ],
            Surface::UpperLimewash,
            SurfaceProjection {
                origin: n0,
                u: -rx,
                v: Vec3::NEG_Y,
            },
        );
        // Far tapered end cap (`+rz` outward)
        let f0 = bot_pts[ix][NZ];
        batch.projected_surface_face_colors(
            [
                f0,
                bot_pts[ix + 1][NZ],
                top_pts[ix + 1][NZ],
                top_pts[ix][NZ],
            ],
            [
                skirt_bot_col,
                skirt_bot_col,
                top_cols[ix + 1][NZ],
                top_cols[ix][NZ],
            ],
            Surface::UpperLimewash,
            SurfaceProjection {
                origin: f0,
                u: rx,
                v: Vec3::NEG_Y,
            },
        );
    }
}

/// Filter out stray exterior patio counter anchors that sat on the concrete sidewalk apron of
/// `OakAndBrassTavern` (`G-W12-5` Part 3).
fn should_skip_rotated_exterior_fixture(role: &str) -> bool {
    role.starts_with("patio_bistro_table")
}

fn emit_q011_rural_fixture(batch: &mut Batch, base: Vec3, rot: Quat, role: &str) {
    let oak = color([0.52, 0.34, 0.20], 1.0);
    let walnut = color([0.34, 0.21, 0.12], 1.0);
    let pine = color([0.68, 0.50, 0.31], 1.0);
    let iron = color([0.23, 0.24, 0.27], 1.0);
    let brass = color([0.85, 0.69, 0.34], 1.0);
    let linen = color([0.89, 0.86, 0.79], 1.0);
    let porcelain = color([0.92, 0.92, 0.90], 1.0);
    let quilt = color([0.32, 0.46, 0.56], 1.0);
    let grain = color([0.74, 0.56, 0.32], 1.0);

    match role {
        "hearth_cookstove" | "brass_hearth_stove" => {
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.44,
                rot,
                Vec3::new(1.42, 0.88, 0.86),
                iron,
                Surface::Sheet,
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
        "oak_bar_counter" | "espresso_counter" => {
            // Panelled walnut tavern bar counter with brass footrail, polished oak bar top & tap font.
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.48,
                rot,
                Vec3::new(1.92, 0.96, 0.66),
                walnut,
                Surface::DoorTimber,
            );
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.99,
                rot,
                Vec3::new(2.04, 0.075, 0.78),
                oak,
                Surface::LibraryReadingOak,
            );
            draw_box_projected(
                batch,
                base + rot * Vec3::new(0.0, 0.16, -0.40),
                rot,
                Vec3::new(1.86, 0.04, 0.04),
                brass,
                Surface::Sheet,
            );
            for tx in [-0.36_f32, 0.36] {
                draw_box_projected(
                    batch,
                    base + rot * Vec3::new(tx, 1.18, 0.0),
                    rot,
                    Vec3::new(0.10, 0.32, 0.10),
                    brass,
                    Surface::Sheet,
                );
            }
        }
        "tavern_dining_table_a" | "tavern_dining_table_b" | "cafe_table" => {
            // Open 4-legged walnut bistro/tavern table with brass foot ferrules.
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.75,
                rot,
                Vec3::new(1.22, 0.055, 0.84),
                oak,
                Surface::LibraryReadingOak,
            );
            for (lx, lz) in [
                (-0.50_f32, -0.32_f32),
                (0.50, -0.32),
                (-0.50, 0.32),
                (0.50, 0.32),
            ] {
                draw_box_projected(
                    batch,
                    base + rot * Vec3::new(lx, 0.36, lz),
                    rot,
                    Vec3::new(0.056, 0.72, 0.056),
                    walnut,
                    Surface::DoorTimber,
                );
                draw_box_projected(
                    batch,
                    base + rot * Vec3::new(lx, 0.04, lz),
                    rot,
                    Vec3::new(0.064, 0.06, 0.064),
                    brass,
                    Surface::Sheet,
                );
            }
        }
        "restroom_toilet" => {
            draw_box_projected(
                batch,
                base + rot * Vec3::new(0.0, 0.20, 0.08),
                rot,
                Vec3::new(0.38, 0.40, 0.48),
                porcelain,
                Surface::ResidentialLimestone,
            );
            draw_box_projected(
                batch,
                base + rot * Vec3::new(0.0, 0.56, -0.20),
                rot,
                Vec3::new(0.42, 0.46, 0.20),
                porcelain,
                Surface::ResidentialLimestone,
            );
        }
        "restroom_vanity" => {
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.40,
                rot,
                Vec3::new(0.76, 0.80, 0.48),
                walnut,
                Surface::DoorTimber,
            );
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.82,
                rot,
                Vec3::new(0.80, 0.06, 0.52),
                porcelain,
                Surface::ResidentialLimestone,
            );
        }
        "farmhouse_trestle_table" | "moisture_scale_desk" | "dry_goods_counter" => {
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.42,
                rot,
                Vec3::new(1.86, 0.84, 0.92),
                oak,
                Surface::DoorTimber,
            );
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.86,
                rot,
                Vec3::new(1.96, 0.08, 1.00),
                pine,
                Surface::LibraryReadingOak,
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
                Surface::DoorTimber,
            );
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.54,
                rot,
                Vec3::new(1.42, 0.18, 1.88),
                quilt,
                Surface::CinemaCloth,
            );
            draw_box_projected(
                batch,
                base + rot * Vec3::new(0.0, 0.66, -0.68),
                rot,
                Vec3::new(1.18, 0.14, 0.42),
                linen,
                Surface::CinemaCloth,
            );
            draw_box_projected(
                batch,
                base + rot * Vec3::new(0.0, 0.56, -0.98),
                rot,
                Vec3::new(1.56, 0.92, 0.10),
                oak,
                Surface::DoorTimber,
            );
        }
        "livestock_stanchion_bay" | "fodder_feed_trough" | "grain_bin_partition" => {
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.38,
                rot,
                Vec3::new(1.92, 0.76, 1.08),
                oak,
                Surface::DoorTimber,
            );
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.78,
                rot,
                Vec3::new(1.74, 0.16, 0.90),
                grain,
                Surface::UpperBoards,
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
                Surface::UpperBoards,
            );
        }
        _ => {
            // Shelving racks, larders, tavern bars, cellar hatches & wooden crates (warm timber + brass).
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.46,
                rot,
                Vec3::new(1.46, 0.92, 0.64),
                oak,
                Surface::DoorTimber,
            );
            draw_box_projected(
                batch,
                base + Vec3::Y * 0.95,
                rot,
                Vec3::new(1.52, 0.07, 0.70),
                pine,
                Surface::LibraryReadingOak,
            );
            draw_box_projected(
                batch,
                base + rot * Vec3::new(0.0, 1.04, 0.0),
                rot,
                Vec3::new(1.18, 0.12, 0.44),
                grain,
                Surface::UpperBoards,
            );
        }
    }
}

/// Expose the shared `sku_atlas_material` handle to `lighting_cycle::VenueVisualSync` so it can
/// locate active-chunk `q013_sku_batch` shelf meshes when `world.stock_revision()` changes.
pub(crate) fn sku_atlas_material_handle(assets: &ViewAssets) -> &Handle<StandardMaterial> {
    &assets.sku_atlas_material
}

/// Compute live shelf facing fill scale (`0.0..=1.0`) for a non-grid retail shelf pod from nearby
/// floor `StockContainer`s and live `VenueDemandSnapshot::stock_ratio_01`.
pub(crate) fn compute_live_shelf_fill_scale(
    pwx: f64,
    pwz: f64,
    live_floor_stock: &[sandbox_world::stock::StockContainer],
    venues: &[sandbox_world::economy::VenueDemandSnapshot],
) -> f32 {
    let mut cap_sum = 0_u32;
    let mut unit_sum = 0_u32;
    for bin in live_floor_stock {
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
    let container_ratio = if cap_sum > 0 {
        Some((unit_sum as f32 / cap_sum as f32).clamp(0.0, 1.0))
    } else {
        None
    };
    let mut best_d2 = 144.0_f64;
    let mut venue_ratio: Option<f32> = None;
    for v in venues {
        let dx = f64::from(v.site.x) + 0.5 - pwx;
        let dz = f64::from(v.site.y) + 0.5 - pwz;
        let d2 = dx * dx + dz * dz;
        if d2 <= best_d2 {
            best_d2 = d2;
            venue_ratio = Some(v.stock_ratio_01.clamp(0.0, 1.0));
        }
    }
    match (container_ratio, venue_ratio) {
        (Some(c), Some(v)) => c.min(v),
        (Some(c), None) => c,
        (None, Some(v)) => v,
        (None, None) => 1.0,
    }
}

/// Rebuild the single-draw `q013_sku_batch` shelf mesh for an active non-grid chunk when
/// `world.stock_revision()` changes so depleted shelves visibly thin out and restocked shelves
/// refill without rebuilding the entire chunk geometry.
pub(crate) fn rebuild_chunk_q013_sku_mesh(
    world: &Sandbox,
    region: &RegionalWorld,
    coord: ChunkCoord,
    supply: &sandbox_world::economy::WorldSupplySnapshot,
) -> Option<Mesh> {
    let merged_pods = world.compile_live_sku_chunk_gpu_instances(coord);
    if merged_pods.is_empty() {
        return None;
    }
    let origin = coord.origin();
    let ox = f64::from(origin.x);
    let oz = f64::from(origin.y);
    let player = world.player();
    let live_floor_stock = world.stock_on_floor(0);
    let batch_view = region.chunk_streaming_batch_view(coord);

    let sample_terrain_y = |wx: f64, wz: f64| -> f32 {
        let p = Point::new(wx.floor() as i32, wz.floor() as i32);
        if crate::terrain_active(world, p) {
            terrain_y(world, origin, (wx - ox) as f32, (wz - oz) as f32)
        } else {
            0.0
        }
    };

    let mut sku_batch = super::sku_atlas::SkuAtlasBatch::default();
    for pod in &merged_pods {
        let pwx = f64::from(pod.pos_scale[0]);
        let pwz = f64::from(pod.pos_scale[2]);
        let over_open_cellar = batch_view.rural_interiors.iter().any(|plan| {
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
        let d = ((f64::from(player.x) - pwx).hypot(f64::from(player.y) - pwz)) as f32;
        if d > 64.0 {
            continue;
        }
        let b_floor_y = sample_terrain_y(pwx, pwz) + 0.32;
        let sx = (pwx - ox) as f32;
        let sz = (pwz - oz) as f32;
        let yaw = -pod.yaw_elev_fill_cold[0];
        let srot = Quat::from_rotation_y(yaw);
        let tier_h = ((pod.yaw_elev_fill_cold[1] - 0.82) * 0.86 + 0.36).clamp(0.32, 1.16);
        let shelf_y = b_floor_y + 0.05 + tier_h;
        let live_fill_scale =
            compute_live_shelf_fill_scale(pwx, pwz, &live_floor_stock, &supply.venues);
        sku_batch.push_live_shelf_pod(
            pod,
            Vec3::new(sx, shelf_y, sz),
            srot,
            yaw,
            live_fill_scale,
            None,
        );
    }
    sku_batch.build_mesh()
}

/// Anchor for a live swappable `OPEN` / `CLOSED` venue status plaque managed by `VenueVisualSync`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct VenuePlaqueAnchor {
    pub site: Point,
    pub world_pos: Vec3,
    pub rotation: Quat,
}

/// Collect up to `max_count` nearby enclosed venue plaque anchors across modular variants,
/// third-place venues (`Cafe`/`TavernPub`), and non-grid commercial buildings around `center_chunk`.
pub(crate) fn collect_nearby_venue_signage_anchors(
    world: &Sandbox,
    region: &RegionalWorld,
    origin: Point,
    center_chunk: ChunkCoord,
    max_count: usize,
) -> Vec<VenuePlaqueAnchor> {
    let player = world.player();
    let pinned = world.pinned_legacy_building();
    let mut out: Vec<VenuePlaqueAnchor> = Vec::new();
    let chunk_near =
        |c: ChunkCoord| (c.x - center_chunk.x).abs() <= 1 && (c.y - center_chunk.y).abs() <= 1;

    for site in region.modular_variants() {
        if site.is_open_air
            || !chunk_near(site.min.chunk())
            || region.is_legacy_building_suppressed(site.id, pinned)
        {
            continue;
        }
        let rel = ground_rel(site.min, origin);
        let base_y = terrain_y(world, origin, rel.x, rel.z);
        if let Some((pos, rot)) = super::modular_venues::status_plaque_anchor(site, origin, base_y)
        {
            out.push(VenuePlaqueAnchor {
                site: site.id,
                world_pos: pos,
                rotation: rot,
            });
        }
    }

    for site in region.third_places() {
        if site.kind.is_open_air()
            || !chunk_near(site.min.chunk())
            || region.is_legacy_building_suppressed(site.id, pinned)
        {
            continue;
        }
        let rel = ground_rel(site.min, origin);
        let base_y = terrain_y(world, origin, rel.x, rel.z);
        if let Some((pos, rot)) = super::third_places::status_plaque_anchor(site, origin, base_y) {
            out.push(VenuePlaqueAnchor {
                site: site.id,
                world_pos: pos,
                rotation: rot,
            });
        }
    }

    if region.features().non_grid_towns {
        use worldgen::regional::NonGridBuildingRole;
        let mut seen_ids = std::collections::HashSet::new();
        for dz in -1..=1 {
            for dx in -1..=1 {
                let nc = ChunkCoord::new(center_chunk.x + dx, center_chunk.y + dz);
                for b in region.non_grid_buildings_in_chunk(nc) {
                    if !seen_ids.insert(b.id) {
                        continue;
                    }
                    let is_venue = matches!(
                        b.role(),
                        NonGridBuildingRole::GroceryShop
                            | NonGridBuildingRole::DinerCafe
                            | NonGridBuildingRole::BarLounge
                            | NonGridBuildingRole::CinemaEntertainment
                            | NonGridBuildingRole::ClinicApothecary
                            | NonGridBuildingRole::HotelLodging
                            | NonGridBuildingRole::CivicHall
                    );
                    if !is_venue {
                        continue;
                    }
                    let rel = ground_rel(b.door_world, origin);
                    let base_y = terrain_y(world, origin, rel.x, rel.z);
                    let out_x = (b.approach_world.x - b.door_world.x) as f32;
                    let out_z = (b.approach_world.y - b.door_world.y) as f32;
                    let len = out_x.hypot(out_z).max(1.0);
                    let nx = out_x / len;
                    let nz = out_z / len;
                    let yaw = nx.atan2(nz);
                    let pos = Vec3::new(
                        rel.x + nx * 0.42 - nz * 0.55,
                        base_y + FLOOR + 2.02,
                        rel.z + nz * 0.42 + nx * 0.55,
                    );
                    out.push(VenuePlaqueAnchor {
                        site: b.door_world,
                        world_pos: pos,
                        rotation: Quat::from_rotation_y(yaw),
                    });
                }
            }
        }
    }

    out.sort_unstable_by_key(|a| {
        let dx = i64::from(a.site.x) - i64::from(player.x);
        let dy = i64::from(a.site.y) - i64::from(player.y);
        (dx * dx + dy * dy, a.site.x, a.site.y)
    });
    out.truncate(max_count);
    out
}

/// Dirty-keyed active `v400` non-grid interior renderer (`0` work outdoors or when unchanged,
/// `0` steady-state `Assets<Mesh>` / `Assets<StandardMaterial>` growth for `G5`/`G6`), plus
/// instant visibility sync switching rotated interiors (`OakAndBrassTavern` & peers) between
/// ISO dollhouse cutaway caps and ArchViz full-height windowed/roofed interior enclosures (`D4`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_active_non_grid_interior(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    mut active: ResMut<ActiveNonGridInterior>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<ViewAssets>,
    mut rot_cutaways: Query<
        &mut Visibility,
        (
            With<RotatedInteriorCutawayPiece>,
            Without<RotatedInteriorArchVizPiece>,
        ),
    >,
    mut rot_archviz: Query<
        &mut Visibility,
        (
            With<RotatedInteriorArchVizPiece>,
            Without<RotatedInteriorCutawayPiece>,
        ),
    >,
) {
    let world = &expedition.world;
    let archviz = expedition.is_archviz();
    let cutaway_vis = if archviz {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    let archviz_vis = if archviz {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut vis in &mut rot_cutaways {
        vis.set_if_neq(cutaway_vis);
    }
    for mut vis in &mut rot_archviz {
        vis.set_if_neq(archviz_vis);
    }
    let force_exterior = expedition.force_exterior;
    let desired_building = if force_exterior {
        None
    } else {
        world.active_non_grid_building()
    };
    let desired_key = desired_building.map(|b| NonGridInteriorKey {
        seed: world.seed(),
        version: world.generation_version(),
        building_id: b.id,
        level: world.player_level(),
        archviz,
        force_exterior,
    });

    if active.key == desired_key && active.render_origin == Some(expedition.render_origin) {
        return;
    }

    if active.key == desired_key {
        if let (Some(entity), Some(anchor_origin)) = (active.entity, active.anchor_origin) {
            commands
                .entity(entity)
                .insert(Transform::from_translation(ground_rel(
                    anchor_origin,
                    expedition.render_origin,
                )));
        }
        active.render_origin = Some(expedition.render_origin);
        return;
    }

    if let Some(prev) = active.entity.take() {
        commands.entity(prev).despawn();
    }
    active.key = desired_key;
    active.anchor_origin = None;
    active.render_origin = Some(expedition.render_origin);
    active.fixture_count = 0;

    let Some(b) = desired_building else {
        return;
    };
    let Some(fixtures) = world.active_non_grid_fixtures() else {
        return;
    };

    let level = world.player_level();
    let anchor_origin = Point::new(
        b.obb.center[0].floor() as i32,
        b.obb.center[1].floor() as i32,
    );
    let (mut batch, fixture_count) =
        build_active_non_grid_interior_batch(world, &b, fixtures, level, anchor_origin, archviz);
    batch.prebuild(assets.live.is_some(), anchor_origin);

    let root = commands
        .spawn((
            ActiveNonGridInteriorRoot(b.id),
            Transform::from_translation(ground_rel(anchor_origin, expedition.render_origin)),
            Visibility::Inherited,
        ))
        .id();
    let _ = batch.spawn(&mut commands, &mut meshes, &assets, root);
    active.entity = Some(root);
    active.anchor_origin = Some(anchor_origin);
    active.fixture_count = fixture_count;
}

fn non_grid_interior_palette(
    role: NonGridBuildingRole,
) -> (Surface, Tint, Surface, Tint, Option<Tint>) {
    match role {
        NonGridBuildingRole::ResidentialHouse
        | NonGridBuildingRole::ApartmentBlock
        | NonGridBuildingRole::HotelLodging => (
            Surface::LivingParquet,
            color([0.78, 0.67, 0.52], 1.0),
            Surface::UpperLimewash,
            color([0.92, 0.89, 0.83], 1.0),
            Some(color([0.56, 0.42, 0.34], 1.0)),
        ),
        NonGridBuildingRole::DinerCafe | NonGridBuildingRole::BarLounge => (
            Surface::KitchenQuarry,
            color([0.80, 0.74, 0.65], 1.0),
            Surface::UpperLimewash,
            color([0.91, 0.86, 0.78], 1.0),
            (role == NonGridBuildingRole::BarLounge).then(|| color([0.48, 0.25, 0.24], 1.0)),
        ),
        NonGridBuildingRole::ClinicApothecary => (
            Surface::ClinicalSheet,
            color([0.85, 0.88, 0.86], 1.0),
            Surface::ClinicalPlaster,
            color([0.93, 0.95, 0.94], 1.0),
            None,
        ),
        NonGridBuildingRole::GroceryShop => (
            Surface::Terrazzo,
            color([0.83, 0.81, 0.75], 1.0),
            Surface::UpperLimewash,
            color([0.93, 0.90, 0.84], 1.0),
            None,
        ),
        NonGridBuildingRole::CivicHall => (
            Surface::LibraryReadingOak,
            color([0.75, 0.63, 0.48], 1.0),
            Surface::AuditoriumPlaster,
            color([0.92, 0.90, 0.85], 1.0),
            Some(color([0.31, 0.43, 0.48], 1.0)),
        ),
        NonGridBuildingRole::CinemaEntertainment => (
            Surface::CinemaAisleCarpet,
            color([0.54, 0.26, 0.30], 1.0),
            Surface::AuditoriumPlaster,
            color([0.84, 0.80, 0.76], 1.0),
            None,
        ),
        NonGridBuildingRole::WorkshopIndustrial | NonGridBuildingRole::WarehouseDepot => (
            Surface::ShopConcrete,
            color([0.72, 0.72, 0.70], 1.0),
            Surface::Concrete,
            color([0.86, 0.85, 0.82], 1.0),
            None,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_non_grid_interior_wall(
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

fn emit_non_grid_interior_fixture_prop(
    batch: &mut Batch,
    base: Vec3,
    rot: Quat,
    anchor: NonGridFixtureAnchor,
    role: NonGridBuildingRole,
    style_hash: u64,
) {
    let oak = color([0.56, 0.39, 0.24], 1.0);
    let walnut = color([0.38, 0.25, 0.16], 1.0);
    let pine = color([0.74, 0.60, 0.42], 1.0);
    let porcelain = color([0.93, 0.93, 0.91], 1.0);
    let steel = color([0.72, 0.75, 0.78], 1.0);
    let dark_iron = color([0.22, 0.24, 0.27], 1.0);
    let linen = color([0.92, 0.90, 0.85], 1.0);
    let brass = color([0.80, 0.65, 0.30], 1.0);
    let h = style_hash
        ^ ((anchor.point.x as u64).wrapping_mul(0x9e37_79b9))
        ^ ((anchor.point.y as u64).wrapping_mul(0x85eb_ca6b));
    let bedding_palette = [
        color([0.28, 0.44, 0.56], 1.0),
        color([0.62, 0.34, 0.28], 1.0),
        color([0.32, 0.48, 0.38], 1.0),
        color([0.54, 0.44, 0.30], 1.0),
    ];
    let blanket = bedding_palette[(h as usize) % bedding_palette.len()];
    let goods_palette = [
        color([0.74, 0.30, 0.24], 1.0),
        color([0.30, 0.54, 0.34], 1.0),
        color([0.82, 0.66, 0.28], 1.0),
        color([0.26, 0.42, 0.62], 1.0),
        color([0.78, 0.52, 0.30], 1.0),
    ];

    let part = |batch: &mut Batch, local: Vec3, size: Vec3, tint: Tint, surf: Surface| {
        draw_box_projected(batch, base + rot * local, rot, size, tint, surf);
    };

    match anchor.kind {
        NonGridFixtureKind::Bed => {
            if role == NonGridBuildingRole::ClinicApothecary {
                part(
                    batch,
                    Vec3::new(0.0, 0.24, 0.0),
                    Vec3::new(1.02, 0.40, 1.88),
                    steel,
                    Surface::Sheet,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.50, 0.0),
                    Vec3::new(0.96, 0.16, 1.80),
                    color([0.92, 0.94, 0.93], 1.0),
                    Surface::ClinicalSheet,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.60, 0.34),
                    Vec3::new(0.92, 0.08, 0.92),
                    color([0.54, 0.72, 0.68], 1.0),
                    Surface::Felt,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.62, -0.66),
                    Vec3::new(0.68, 0.12, 0.34),
                    linen,
                    Surface::Felt,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.56, -0.92),
                    Vec3::new(1.04, 0.76, 0.07),
                    steel,
                    Surface::Sheet,
                );
            } else {
                part(
                    batch,
                    Vec3::new(0.0, 0.20, 0.0),
                    Vec3::new(1.24, 0.34, 1.82),
                    oak,
                    Surface::Oak,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.44, 0.0),
                    Vec3::new(1.16, 0.18, 1.74),
                    linen,
                    Surface::Felt,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.50, 0.26),
                    Vec3::new(1.18, 0.12, 1.12),
                    blanket,
                    Surface::Felt,
                );
                for px in [-0.28_f32, 0.28] {
                    part(
                        batch,
                        Vec3::new(px, 0.58, -0.60),
                        Vec3::new(0.46, 0.12, 0.32),
                        linen,
                        Surface::Felt,
                    );
                }
                part(
                    batch,
                    Vec3::new(0.0, 0.52, -0.88),
                    Vec3::new(1.28, 0.88, 0.09),
                    walnut,
                    Surface::Oak,
                );
                part(
                    batch,
                    Vec3::new(0.84, 0.26, -0.62),
                    Vec3::new(0.38, 0.52, 0.38),
                    oak,
                    Surface::Oak,
                );
                part(
                    batch,
                    Vec3::new(0.84, 0.64, -0.62),
                    Vec3::new(0.18, 0.22, 0.18),
                    brass,
                    Surface::Felt,
                );
            }
        }
        NonGridFixtureKind::Toilet => {
            part(
                batch,
                Vec3::new(0.0, 0.19, 0.08),
                Vec3::new(0.38, 0.38, 0.48),
                porcelain,
                Surface::ResidentialLimestone,
            );
            part(
                batch,
                Vec3::new(0.0, 0.40, 0.10),
                Vec3::new(0.42, 0.05, 0.46),
                linen,
                Surface::ResidentialLimestone,
            );
            part(
                batch,
                Vec3::new(0.0, 0.56, -0.22),
                Vec3::new(0.44, 0.48, 0.20),
                porcelain,
                Surface::ResidentialLimestone,
            );
            part(
                batch,
                Vec3::new(0.24, 0.72, -0.20),
                Vec3::new(0.08, 0.04, 0.04),
                steel,
                Surface::Sheet,
            );
        }
        NonGridFixtureKind::Shower => {
            part(
                batch,
                Vec3::new(0.0, 0.05, 0.0),
                Vec3::new(0.92, 0.10, 0.92),
                color([0.86, 0.88, 0.89], 1.0),
                Surface::KitchenQuarry,
            );
            part(
                batch,
                Vec3::new(0.0, 0.92, -0.42),
                Vec3::new(0.92, 1.72, 0.08),
                color([0.88, 0.91, 0.92], 1.0),
                Surface::ClinicalPlaster,
            );
            part(
                batch,
                Vec3::new(0.0, 1.15, -0.34),
                Vec3::new(0.05, 1.40, 0.05),
                steel,
                Surface::Sheet,
            );
            part(
                batch,
                Vec3::new(0.0, 1.82, -0.22),
                Vec3::new(0.22, 0.05, 0.26),
                steel,
                Surface::Sheet,
            );
            part(
                batch,
                Vec3::new(0.36, 1.02, -0.32),
                Vec3::new(0.18, 0.42, 0.06),
                color([0.42, 0.62, 0.70], 1.0),
                Surface::Felt,
            );
        }
        NonGridFixtureKind::Vanity => {
            part(
                batch,
                Vec3::new(0.0, 0.39, 0.0),
                Vec3::new(0.76, 0.78, 0.48),
                oak,
                Surface::Oak,
            );
            part(
                batch,
                Vec3::new(0.0, 0.81, 0.0),
                Vec3::new(0.82, 0.07, 0.52),
                porcelain,
                Surface::ResidentialLimestone,
            );
            part(
                batch,
                Vec3::new(0.0, 0.92, -0.14),
                Vec3::new(0.06, 0.18, 0.10),
                steel,
                Surface::Sheet,
            );
            part(
                batch,
                Vec3::new(0.0, 1.36, -0.20),
                Vec3::new(0.64, 0.66, 0.05),
                walnut,
                Surface::Oak,
            );
            part(
                batch,
                Vec3::new(0.0, 1.36, -0.17),
                Vec3::new(0.54, 0.56, 0.03),
                color([0.62, 0.72, 0.78], 1.0),
                Surface::Concrete,
            );
        }
        NonGridFixtureKind::Stove => {
            let body_surf = if matches!(
                role,
                NonGridBuildingRole::DinerCafe | NonGridBuildingRole::HotelLodging
            ) {
                Surface::Sheet
            } else {
                Surface::Concrete
            };
            let body_tint = if body_surf == Surface::Sheet {
                steel
            } else {
                color([0.30, 0.32, 0.35], 1.0)
            };
            part(
                batch,
                Vec3::new(0.0, 0.43, 0.0),
                Vec3::new(0.86, 0.86, 0.68),
                body_tint,
                body_surf,
            );
            part(
                batch,
                Vec3::new(0.0, 0.68, 0.35),
                Vec3::new(0.64, 0.05, 0.05),
                steel,
                Surface::Sheet,
            );
            for (bx, bz) in [(-0.20, -0.14), (0.20, -0.14), (-0.20, 0.14), (0.20, 0.14)] {
                part(
                    batch,
                    Vec3::new(bx, 0.88, bz),
                    Vec3::new(0.22, 0.03, 0.22),
                    dark_iron,
                    Surface::Concrete,
                );
            }
            part(
                batch,
                Vec3::new(-0.20, 0.96, 0.14),
                Vec3::new(0.24, 0.14, 0.24),
                color([0.74, 0.44, 0.26], 1.0),
                Surface::Sheet,
            );
            part(
                batch,
                Vec3::new(0.0, 1.04, -0.30),
                Vec3::new(0.86, 0.36, 0.08),
                color([0.84, 0.84, 0.80], 1.0),
                Surface::KitchenQuarry,
            );
        }
        NonGridFixtureKind::Fridge => {
            part(
                batch,
                Vec3::new(0.0, 0.86, 0.0),
                Vec3::new(0.72, 1.72, 0.66),
                color([0.89, 0.91, 0.92], 1.0),
                Surface::ClinicalPlaster,
            );
            part(
                batch,
                Vec3::new(0.0, 1.24, 0.335),
                Vec3::new(0.70, 0.025, 0.02),
                dark_iron,
                Surface::Sheet,
            );
            for hy in [0.90_f32, 1.46] {
                part(
                    batch,
                    Vec3::new(0.24, hy, 0.355),
                    Vec3::new(0.04, 0.28, 0.04),
                    steel,
                    Surface::Sheet,
                );
            }
        }
        NonGridFixtureKind::DiningSeat => {
            // Table + paired cushioned timber dining chair.
            part(
                batch,
                Vec3::new(0.0, 0.74, 0.0),
                Vec3::new(0.84, 0.06, 0.74),
                oak,
                Surface::Oak,
            );
            for (lx, lz) in [(-0.34, -0.28), (0.34, -0.28), (-0.34, 0.28), (0.34, 0.28)] {
                part(
                    batch,
                    Vec3::new(lx, 0.36, lz),
                    Vec3::new(0.07, 0.72, 0.07),
                    walnut,
                    Surface::Oak,
                );
            }
            part(
                batch,
                Vec3::new(-0.14, 0.79, 0.0),
                Vec3::new(0.24, 0.03, 0.24),
                porcelain,
                Surface::ResidentialLimestone,
            );
            part(
                batch,
                Vec3::new(0.18, 0.81, -0.06),
                Vec3::new(0.09, 0.10, 0.09),
                color([0.30, 0.48, 0.54], 1.0),
                Surface::ResidentialLimestone,
            );
            part(
                batch,
                Vec3::new(0.0, 0.44, 0.48),
                Vec3::new(0.42, 0.07, 0.40),
                blanket,
                Surface::CinemaCloth,
            );
            part(
                batch,
                Vec3::new(0.0, 0.72, 0.66),
                Vec3::new(0.42, 0.50, 0.06),
                oak,
                Surface::Oak,
            );
            for (cx, cz) in [(-0.17, 0.32), (0.17, 0.32), (-0.17, 0.64), (0.17, 0.64)] {
                part(
                    batch,
                    Vec3::new(cx, 0.22, cz),
                    Vec3::new(0.055, 0.44, 0.055),
                    walnut,
                    Surface::Oak,
                );
            }
        }
        NonGridFixtureKind::Workstation => {
            if role == NonGridBuildingRole::WorkshopIndustrial {
                part(
                    batch,
                    Vec3::new(0.0, 0.84, 0.0),
                    Vec3::new(1.24, 0.09, 0.66),
                    pine,
                    Surface::Oak,
                );
                for (lx, lz) in [(-0.54, -0.26), (0.54, -0.26), (-0.54, 0.26), (0.54, 0.26)] {
                    part(
                        batch,
                        Vec3::new(lx, 0.40, lz),
                        Vec3::new(0.08, 0.80, 0.08),
                        dark_iron,
                        Surface::Sheet,
                    );
                }
                part(
                    batch,
                    Vec3::new(-0.34, 0.98, 0.08),
                    Vec3::new(0.32, 0.18, 0.20),
                    color([0.68, 0.24, 0.20], 1.0),
                    Surface::Sheet,
                );
                part(
                    batch,
                    Vec3::new(0.36, 0.95, -0.06),
                    Vec3::new(0.20, 0.14, 0.24),
                    steel,
                    Surface::Sheet,
                );
            } else {
                // Polished service / checkout / office desk with register/monitor.
                part(
                    batch,
                    Vec3::new(0.0, 0.45, 0.0),
                    Vec3::new(1.18, 0.90, 0.56),
                    oak,
                    Surface::Oak,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.93, 0.0),
                    Vec3::new(1.24, 0.07, 0.62),
                    porcelain,
                    Surface::ResidentialLimestone,
                );
                part(
                    batch,
                    Vec3::new(-0.22, 1.12, -0.04),
                    Vec3::new(0.34, 0.28, 0.22),
                    dark_iron,
                    Surface::Concrete,
                );
                part(
                    batch,
                    Vec3::new(0.28, 1.00, 0.04),
                    Vec3::new(0.28, 0.06, 0.22),
                    linen,
                    Surface::Felt,
                );
            }
        }
        NonGridFixtureKind::RetailShelf => {
            let rack_surf = if role == NonGridBuildingRole::WarehouseDepot {
                Surface::Sheet
            } else {
                Surface::Oak
            };
            let rack_tint = if rack_surf == Surface::Sheet {
                steel
            } else {
                oak
            };
            for sx in [-0.52_f32, 0.52] {
                part(
                    batch,
                    Vec3::new(sx, 0.78, 0.0),
                    Vec3::new(0.06, 1.56, 0.44),
                    rack_tint,
                    rack_surf,
                );
            }
            for (ti, sy) in [0.22_f32, 0.72, 1.22].into_iter().enumerate() {
                part(
                    batch,
                    Vec3::new(0.0, sy, 0.0),
                    Vec3::new(1.04, 0.05, 0.42),
                    pine,
                    rack_surf,
                );
                for bi in 0..3 {
                    let bx = -0.30 + bi as f32 * 0.30;
                    let g_tint = goods_palette[((h as usize) + ti * 3 + bi) % goods_palette.len()];
                    part(
                        batch,
                        Vec3::new(bx, sy + 0.16, 0.02),
                        Vec3::new(0.22, 0.26, 0.26),
                        g_tint,
                        Surface::Felt,
                    );
                }
            }
        }
        NonGridFixtureKind::BookshopShelf => {
            for sx in [-0.54_f32, 0.54] {
                part(
                    batch,
                    Vec3::new(sx, 0.86, 0.0),
                    Vec3::new(0.06, 1.72, 0.36),
                    walnut,
                    Surface::LibraryReadingOak,
                );
            }
            part(
                batch,
                Vec3::new(0.0, 0.86, -0.16),
                Vec3::new(1.08, 1.72, 0.04),
                oak,
                Surface::LibraryReadingOak,
            );
            for (ti, sy) in [0.20_f32, 0.62, 1.04, 1.46].into_iter().enumerate() {
                part(
                    batch,
                    Vec3::new(0.0, sy, 0.0),
                    Vec3::new(1.08, 0.045, 0.34),
                    oak,
                    Surface::LibraryReadingOak,
                );
                for bi in 0..4 {
                    let bx = -0.36 + bi as f32 * 0.24;
                    let b_tint = goods_palette[((h as usize) + ti * 2 + bi) % goods_palette.len()];
                    part(
                        batch,
                        Vec3::new(bx, sy + 0.15, 0.02),
                        Vec3::new(0.19, 0.24, 0.20),
                        b_tint,
                        Surface::CinemaCloth,
                    );
                }
            }
        }
        NonGridFixtureKind::EntertainmentSeat => {
            part(
                batch,
                Vec3::new(0.0, 0.26, 0.0),
                Vec3::new(0.96, 0.32, 0.72),
                blanket,
                Surface::CinemaCloth,
            );
            part(
                batch,
                Vec3::new(0.0, 0.62, -0.28),
                Vec3::new(0.96, 0.46, 0.18),
                blanket,
                Surface::CinemaCloth,
            );
            for ax in [-0.42_f32, 0.42] {
                part(
                    batch,
                    Vec3::new(ax, 0.46, 0.02),
                    Vec3::new(0.14, 0.24, 0.66),
                    walnut,
                    Surface::Oak,
                );
            }
            part(
                batch,
                Vec3::new(0.0, 0.22, 0.62),
                Vec3::new(0.68, 0.38, 0.40),
                oak,
                Surface::Oak,
            );
        }
        NonGridFixtureKind::ArcadeCabinet => {
            part(
                batch,
                Vec3::new(0.0, 0.84, 0.0),
                Vec3::new(0.66, 1.68, 0.62),
                color([0.20, 0.26, 0.42], 1.0),
                Surface::Concrete,
            );
            part(
                batch,
                Vec3::new(0.0, 1.18, 0.28),
                Vec3::new(0.54, 0.42, 0.08),
                color([0.24, 0.68, 0.72], 1.0),
                Surface::ClinicalSheet,
            );
            part(
                batch,
                Vec3::new(0.0, 0.84, 0.34),
                Vec3::new(0.62, 0.12, 0.24),
                color([0.78, 0.28, 0.24], 1.0),
                Surface::Felt,
            );
            part(
                batch,
                Vec3::new(0.0, 1.56, 0.26),
                Vec3::new(0.58, 0.16, 0.12),
                brass,
                Surface::Felt,
            );
        }
        NonGridFixtureKind::StageSeat => {
            let velvet = color([0.62, 0.18, 0.22], 1.0);
            part(
                batch,
                Vec3::new(0.0, 0.40, 0.0),
                Vec3::new(0.58, 0.12, 0.50),
                velvet,
                Surface::CinemaCloth,
            );
            part(
                batch,
                Vec3::new(0.0, 0.74, -0.22),
                Vec3::new(0.58, 0.58, 0.12),
                velvet,
                Surface::CinemaCloth,
            );
            for ax in [-0.30_f32, 0.30] {
                part(
                    batch,
                    Vec3::new(ax, 0.34, 0.0),
                    Vec3::new(0.07, 0.56, 0.48),
                    walnut,
                    Surface::DoorTimber,
                );
            }
        }
    }
}

pub(super) fn build_active_non_grid_interior_batch(
    world: &Sandbox,
    b: &NonGridBuilding,
    fixtures: &NonGridInteriorFixtures,
    level: i8,
    anchor_origin: Point,
    archviz: bool,
) -> (Batch, usize) {
    let mut batch = Batch::default();
    let ox = f64::from(anchor_origin.x);
    let oz = f64::from(anchor_origin.y);
    let center = Vec3::new(
        (b.obb.center[0] - ox) as f32,
        0.0,
        (b.obb.center[1] - oz) as f32,
    );
    let rot = Quat::from_rotation_y(-(b.obb.angle_rad as f32));
    let hw = (b.obb.half_extents[0] as f32).max(1.8);
    let hd = (b.obb.half_extents[1] as f32).max(1.8);
    let wall_t = NON_GRID_WALL_THICKNESS_M;
    let storey_h = non_grid_storey_height(b);
    let (min_ty, max_ty) = non_grid_obb_terrain_minmax(world, b);
    let floor_y = max_ty + 0.24 + f32::from(level.max(0)) * storey_h;
    let floor_top_y = floor_y + 0.04;

    let (floor_surf, floor_tint, wall_surf, wall_tint, rug_tint) =
        non_grid_interior_palette(fixtures.role);

    // 1. Watertight role-finished floor slab + sloped-hillside skirt plinth on ground level.
    draw_box_projected(
        &mut batch,
        center + Vec3::Y * (floor_y + 0.01),
        rot,
        Vec3::new(hw * 2.0, 0.06, hd * 2.0),
        floor_tint,
        floor_surf,
    );
    if level == 0 {
        let skirt_bot = min_ty - 0.50;
        let skirt_h = (floor_y - 0.02 - skirt_bot).max(0.24);
        draw_box_projected(
            &mut batch,
            center + Vec3::Y * (skirt_bot + skirt_h * 0.5),
            rot,
            Vec3::new(
                (hw * 2.0 - 0.04).max(1.0),
                skirt_h,
                (hd * 2.0 - 0.04).max(1.0),
            ),
            color([0.56, 0.55, 0.52], 1.0),
            Surface::TowerDressedStone,
        );
    }
    if let Some(rug) = rug_tint
        && hw >= 2.6
        && hd >= 2.4
    {
        draw_box_projected(
            &mut batch,
            center + Vec3::Y * (floor_top_y + 0.005),
            rot,
            Vec3::new((hw * 0.92).min(3.8), 0.010, (hd * 0.84).min(3.2)),
            rug,
            Surface::Carpet,
        );
    }

    // 2. Perimeter walls (`0.18 m` thick): stepped back (`1.46 m`) vs front (`0.96 m`) matte
    //    charcoal-black poché cutaway in ISO; full-height windowed enclosure in ArchViz.
    let iso_cam_xz = Vec3::new(36.0, 0.0, 40.0).normalize();
    let wall_h_for = |outward_local: Vec3| -> f32 {
        if archviz {
            (storey_h - 0.08).clamp(2.50, 3.22)
        } else if (rot * outward_local).dot(iso_cam_xz) < 0.12 {
            NON_GRID_ISO_BACK_WALL_H
        } else {
            NON_GRID_ISO_CUTAWAY_WALL_H
        }
    };
    let wall_h = if archviz {
        (storey_h - 0.08).clamp(2.50, 3.22)
    } else {
        NON_GRID_ISO_CUTAWAY_WALL_H
    };
    let c = b.obb.angle_rad.cos();
    let s = b.obb.angle_rad.sin();
    let ddx = f64::from(b.door_world.x) - b.obb.center[0];
    let ddz = f64::from(b.door_world.y) - b.obb.center[1];
    let door_lx = (ddx * c + ddz * s) as f32;
    let door_lz = (-ddx * s + ddz * c) as f32;

    // `+X` wall (`front_side == 0`) & `-X` wall (`front_side == 1`) run full `[-hd, +hd]`.
    emit_non_grid_interior_wall(
        &mut batch,
        center,
        rot,
        false,
        hw - wall_t * 0.5,
        -1.0,
        -hd,
        hd,
        floor_top_y,
        wall_h_for(Vec3::X),
        wall_t,
        wall_tint,
        wall_surf,
        archviz,
        (b.party_sides & 1) != 0,
        (level == 0 && b.front_side == 0).then_some(door_lz),
    );
    emit_non_grid_interior_wall(
        &mut batch,
        center,
        rot,
        false,
        -hw + wall_t * 0.5,
        1.0,
        -hd,
        hd,
        floor_top_y,
        wall_h_for(Vec3::NEG_X),
        wall_t,
        wall_tint,
        wall_surf,
        archviz,
        (b.party_sides & 2) != 0,
        (level == 0 && b.front_side == 1).then_some(door_lz),
    );
    // `+Z` wall (`front_side == 2`) & `-Z` wall (`front_side == 3`) trimmed inside X walls.
    let z_lo = -hw + wall_t + 0.002;
    let z_hi = hw - wall_t - 0.002;
    emit_non_grid_interior_wall(
        &mut batch,
        center,
        rot,
        true,
        hd - wall_t * 0.5,
        -1.0,
        z_lo,
        z_hi,
        floor_top_y,
        wall_h_for(Vec3::Z),
        wall_t,
        wall_tint,
        wall_surf,
        archviz,
        (b.party_sides & 4) != 0,
        (level == 0 && b.front_side == 2).then_some(door_lx),
    );
    emit_non_grid_interior_wall(
        &mut batch,
        center,
        rot,
        true,
        -hd + wall_t * 0.5,
        1.0,
        z_lo,
        z_hi,
        floor_top_y,
        wall_h_for(Vec3::NEG_Z),
        wall_t,
        wall_tint,
        wall_surf,
        archviz,
        (b.party_sides & 8) != 0,
        (level == 0 && b.front_side == 3).then_some(door_lx),
    );

    // 3. Bright warm plaster ceiling slab + luminaire trim housings in ArchViz mode.
    if archviz {
        let ceil_y = floor_top_y + wall_h + 0.04;
        draw_box_projected(
            &mut batch,
            center + Vec3::Y * ceil_y,
            rot,
            Vec3::new(hw * 2.0, 0.08, hd * 2.0),
            color([0.95, 0.94, 0.91], 1.0),
            Surface::UpperLimewash,
        );
        draw_box_projected(
            &mut batch,
            center + Vec3::Y * (floor_top_y + wall_h - 0.03),
            rot,
            Vec3::new(0.84, 0.05, 0.34),
            color([0.96, 0.94, 0.88], 1.0),
            Surface::ResidentialLimestone,
        );
    }

    // 4. Compact oak staircase flight on multi-storey buildings.
    let clear_hx = (hw - wall_t - 0.42).max(0.5);
    let clear_hz = (hd - wall_t - 0.42).max(0.5);
    let clamp_to_room = |pt: Point| -> Vec3 {
        let dx = f64::from(pt.x) - b.obb.center[0];
        let dz = f64::from(pt.y) - b.obb.center[1];
        let lx = ((dx * c + dz * s) as f32).clamp(-clear_hx, clear_hx);
        let lz = ((-dx * s + dz * c) as f32).clamp(-clear_hz, clear_hz);
        center + rot * Vec3::new(lx, floor_top_y, lz)
    };
    if fixtures.storey_count > 1 {
        let stair_base = clamp_to_room(fixtures.stair_tile);
        let step_count = if archviz { 9 } else { 5 };
        let tread_oak = color([0.52, 0.36, 0.22], 1.0);
        for si in 0..step_count {
            let sy = 0.10 + si as f32 * 0.20;
            let sz = -0.55 + si as f32 * 0.22;
            draw_box_projected(
                &mut batch,
                stair_base + rot * Vec3::new(0.0, sy * 0.5, sz),
                rot,
                Vec3::new(0.88, sy, 0.22),
                tread_oak,
                Surface::Oak,
            );
        }
    }

    // 5. Textured interior props at every `NonGridInteriorFixtures` anchor on the active floor.
    let mut fixture_count = 0usize;
    for &anchor in fixtures.anchors.iter().filter(|a| a.level == level) {
        let base = clamp_to_room(anchor.point);
        emit_non_grid_interior_fixture_prop(
            &mut batch,
            base,
            rot,
            anchor,
            fixtures.role,
            b.style_hash,
        );
        fixture_count += 1;
    }

    (batch, fixture_count)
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
            stoop_skirt: 0.0,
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
            true,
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

    #[test]
    fn sync_active_non_grid_interior_spawns_fixtures_and_despawns_without_asset_leaks() {
        use worldgen::storeys::StoreyPosition;

        let region =
            RegionalWorld::with_version(42, worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION)
                .expect("v400 regional world");
        let (bldg, fixtures) = region
            .non_grid_towns()
            .iter()
            .flat_map(|t| t.buildings.iter())
            .copied()
            .find_map(|b| {
                if b.use_kind == ParcelUse::PocketPark {
                    return None;
                }
                if region
                    .non_grid_building_at_door_or_interior(b.approach_world)
                    .is_some()
                {
                    return None;
                }
                let fx = region.non_grid_interior_fixtures(b.id)?;
                let has_lvl0_anchor = fx.anchors.iter().any(|a| a.level == 0);
                let entry_matches = region
                    .non_grid_building_at_door_or_interior(fx.entry)
                    .is_some_and(|hit| hit.id == b.id);
                (has_lvl0_anchor && entry_matches).then_some((b, fx))
            })
            .expect("v400 non-grid building with ground fixtures and outdoor approach");

        let world = Sandbox::from_region_at(region, bldg.approach_world)
            .expect("sandbox at outdoor approach");
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<ActiveNonGridInterior>()
            .insert_resource(crate::Expedition::test_instance(world))
            .insert_resource(ViewAssets {
                prints: default(),
                dressing_index: default(),
                street_vehicles: Default::default(),
                emergency: Default::default(),
                tract_trade: Default::default(),
                highstreet: Default::default(),
                works_loading: Default::default(),
                market_receiving: super::super::market_receiving::Models::test_assets(),
                preserves: Default::default(),
                gallery_exteriors: Default::default(),
                panes: Default::default(),
                hotel_diffuser: Handle::default(),
                lamp_bulb: Handle::default(),
                sku_atlas_material: Handle::default(),
                xpbd_awning_materials: Default::default(),
                kit: super::super::Kit::default(),
                material: Handle::default(),
                live: None,
                models: Vec::new(),
            })
            .add_systems(Update, sync_active_non_grid_interior);

        let initial_materials = app.world().resource::<Assets<StandardMaterial>>().len();

        // 1. Outdoors -> zero interior entities and zero meshes spawned.
        app.update();
        {
            let active = app.world().resource::<ActiveNonGridInterior>();
            assert!(active.entity.is_none());
            assert_eq!(active.fixture_count, 0);
            assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 0);
            assert_eq!(
                app.world().resource::<Assets<StandardMaterial>>().len(),
                initial_materials
            );
        }

        // 2. Enter non-grid building in ISO mode -> spawns furnished interior root & fixtures.
        assert!(
            app.world_mut()
                .resource_mut::<crate::Expedition>()
                .world
                .teleport_to_storey(StoreyPosition {
                    point: fixtures.entry,
                    level: 0,
                })
        );
        app.update();
        let expected_ground_fixtures = fixtures.anchors.iter().filter(|a| a.level == 0).count();
        let indoor_meshes = app.world().resource::<Assets<Mesh>>().len();
        {
            let active = app.world().resource::<ActiveNonGridInterior>();
            assert!(active.entity.is_some());
            assert_eq!(active.fixture_count, expected_ground_fixtures);
            assert!(indoor_meshes > 0);
            assert_eq!(
                app.world().resource::<Assets<StandardMaterial>>().len(),
                initial_materials,
                "sync_active_non_grid_interior must create zero new StandardMaterial handles"
            );
        }

        // 3. Steady-state stationary frames indoors -> zero mesh or material growth (`G5`).
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), indoor_meshes);
        assert_eq!(
            app.world().resource::<Assets<StandardMaterial>>().len(),
            initial_materials
        );

        // 4. Rebase `render_origin` indoors -> O(1) Transform shift with zero mesh rebuilds.
        {
            let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
            exp.render_origin = Point::new(exp.render_origin.x + 24, exp.render_origin.y - 24);
        }
        app.update();
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), indoor_meshes);

        // 5. Switch to ArchViz -> rebuilds full-height interior + warm ceiling with zero material leaks.
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .camera_mode = crate::CameraMode::ArchVizPerspective;
        app.update();
        assert!(
            app.world()
                .resource::<ActiveNonGridInterior>()
                .entity
                .is_some()
        );
        assert_eq!(
            app.world().resource::<Assets<StandardMaterial>>().len(),
            initial_materials
        );

        // 6. Exit outdoors -> despawns interior cleanly with zero lingering roots or material leaks.
        assert!(
            app.world_mut()
                .resource_mut::<crate::Expedition>()
                .world
                .teleport_to_storey(StoreyPosition {
                    point: bldg.approach_world,
                    level: 0,
                })
        );
        app.update();
        {
            let active = app.world().resource::<ActiveNonGridInterior>();
            assert!(active.entity.is_none());
            assert_eq!(active.fixture_count, 0);
        }
        let remaining_roots = app
            .world_mut()
            .query::<&ActiveNonGridInteriorRoot>()
            .iter(app.world())
            .count();
        assert_eq!(remaining_roots, 0);
        assert_eq!(
            app.world().resource::<Assets<StandardMaterial>>().len(),
            initial_materials
        );
    }

    #[test]
    fn wall_box_bands_overlap_vertically_to_seal_inter_storey_seam_cracks() {
        let mut batch = Batch::default();
        draw_wall_box_projected(
            &mut batch,
            Vec3::ZERO,
            Quat::IDENTITY,
            4.0,
            3.0,
            10.0,
            19.6,
            color([0.75, 0.62, 0.52], 1.0),
            Surface::StripBrick,
        );
        let ys: Vec<f32> = batch.positions.iter().map(|p| p[1]).collect();
        assert!(
            batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::StripBrick),
            "wall must tag Surface::StripBrick"
        );
        let min_y = ys.iter().copied().fold(f32::INFINITY, f32::min);
        let max_y = ys.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(
            min_y <= 9.985 && max_y >= 19.615,
            "wall vertical span must extend >=1.5 cm past floor/eave joints to seal sky cracks: [{min_y}, {max_y}]"
        );
        // Verify plinth seam overlap (band 0 top > band 1 bottom).
        let y_plinth = 10.0 + 1.15_f32;
        assert!(ys.iter().any(|&y| (y - (y_plinth + 0.015)).abs() < 0.002));
        assert!(ys.iter().any(|&y| (y - (y_plinth - 0.015)).abs() < 0.002));
    }

    #[test]
    fn rotated_interior_dual_mode_encloses_archviz_and_toggles_iso_without_allocs() {
        let mut base = Batch::default();
        let mut cutaway = Batch::default();
        let mut archviz = Batch::default();
        let mut bulbs = Batch::default();
        let mut lights = Vec::new();
        let spec = worldgen::ArchitecturalWallSpec::SLIM_DEFAULT;
        let floor_y = 12.0_f32;
        // Emit a 5x5 rotated tavern footprint with an open front door at (2, 0).
        let solid = |x: i32, z: i32| (x == 0 || x == 4 || z == 0 || z == 4) && !(x == 2 && z == 0);
        for z in 0..5 {
            for x in 0..5 {
                let passable = !solid(x, z);
                emit_rotated_interior_cell_dual_mode(
                    &mut base,
                    &mut cutaway,
                    &mut archviz,
                    Vec3::new((x as f32 - 2.0) * 2.0, 0.0, (z as f32 - 2.0) * 2.0),
                    Quat::IDENTITY,
                    floor_y,
                    2.0,
                    2.0,
                    x,
                    z,
                    5,
                    5,
                    passable,
                    color([0.62, 0.44, 0.27], 1.0),
                    Surface::LivingParquet,
                    color([0.66, 0.42, 0.31], 1.0),
                    Surface::StripBrick,
                    color([0.90, 0.86, 0.78], 1.0),
                    spec,
                    solid,
                );
            }
        }
        emit_rotated_interior_archviz_roof_and_lights(
            &mut archviz,
            &mut bulbs,
            &mut lights,
            Vec3::ZERO,
            Quat::IDENTITY,
            floor_y,
            5.0,
            5.0,
            color([0.66, 0.42, 0.31], 1.0),
            Surface::StripBrick,
            color([0.46, 0.28, 0.22], 1.0),
            Surface::RoofTile,
            42,
        );

        assert!(cutaway.has_any_content(), "ISO cutaway poché cap must emit");
        let expected_poche = color(LINDEN_POCHE_RGB, 1.0);
        assert!(
            cutaway.colors.iter().any(|c| {
                (c[0] - expected_poche[0]).abs() < 1e-4
                    && (c[1] - expected_poche[1]).abs() < 1e-4
                    && (c[2] - expected_poche[2]).abs() < 1e-4
            }),
            "ISO cutaway poché cap must emit crisp matte charcoal-black LINDEN tint"
        );
        let max_cutaway_y = cutaway
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            max_cutaway_y >= floor_y + 1.48,
            "raised back ISO cutaway walls must reach architectural model height (>= 1.48 m), got {:.3}",
            max_cutaway_y - floor_y
        );
        assert!(
            archviz
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::CinemaCloth),
            "ArchViz tavern walls must include framed canvas artwork trim"
        );
        assert!(
            should_skip_rotated_exterior_fixture("patio_bistro_table_west")
                && should_skip_rotated_exterior_fixture("patio_bistro_table_east")
                && !should_skip_rotated_exterior_fixture("oak_bar_counter"),
            "stray exterior patio sidewalk counter anchors must be skipped while interior bar remains"
        );
        assert!(
            archviz
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::FacadeGlass),
            "ArchViz enclosure must include glazed windows"
        );
        assert!(
            archviz
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::UpperBoards),
            "ArchViz enclosure must include timber plank ceiling"
        );
        assert!(
            archviz
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::RoofTile),
            "ArchViz enclosure must include exterior roof"
        );
        assert!(
            bulbs.has_geometry() && lights.len() >= 2,
            "ArchViz tavern must emit warm pendant/sconce bulbs and PointLight anchors"
        );
        let max_archviz_y = archviz
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            max_archviz_y > floor_y + ROTATED_ARCHVIZ_WALL_H + 1.0,
            "ArchViz enclosure must reach full wall + roof height, got {max_archviz_y}"
        );

        // Verify live ISO <-> ArchViz toggle flips `RotatedInteriorCutawayPiece` &
        // `RotatedInteriorArchVizPiece` with zero mesh or StandardMaterial allocations (`G5`/`G6`).
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<ActiveNonGridInterior>()
            .insert_resource(crate::Expedition::test_instance(Sandbox::new(42)))
            .insert_resource(ViewAssets {
                prints: default(),
                dressing_index: default(),
                street_vehicles: Default::default(),
                emergency: Default::default(),
                tract_trade: Default::default(),
                highstreet: Default::default(),
                works_loading: Default::default(),
                market_receiving: super::super::market_receiving::Models::test_assets(),
                preserves: Default::default(),
                gallery_exteriors: Default::default(),
                panes: Default::default(),
                hotel_diffuser: Handle::default(),
                lamp_bulb: Handle::default(),
                sku_atlas_material: Handle::default(),
                xpbd_awning_materials: Default::default(),
                kit: super::super::Kit::default(),
                material: Handle::default(),
                live: None,
                models: Vec::new(),
            })
            .add_systems(Update, sync_active_non_grid_interior);

        let cut_ent = app
            .world_mut()
            .spawn((RotatedInteriorCutawayPiece, Visibility::Inherited))
            .id();
        let av_ent = app
            .world_mut()
            .spawn((RotatedInteriorArchVizPiece, Visibility::Hidden))
            .id();

        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(cut_ent).unwrap(),
            Visibility::Inherited
        );
        assert_eq!(
            *app.world().get::<Visibility>(av_ent).unwrap(),
            Visibility::Hidden
        );

        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .camera_mode = crate::CameraMode::ArchVizPerspective;
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(cut_ent).unwrap(),
            Visibility::Hidden
        );
        assert_eq!(
            *app.world().get::<Visibility>(av_ent).unwrap(),
            Visibility::Inherited
        );
        assert_eq!(app.world().resource::<Assets<StandardMaterial>>().len(), 0);
    }

    #[test]
    fn beveled_winter_snowbank_berms_stay_terrain_grounded_and_clear_footpath_trench() {
        let snow_tint = color([0.94, 0.96, 0.99], 1.0);
        // Sloped winter yard (`18%` cross-slope, `12%` longitudinal grade).
        let sample_ty = |lx: f32, lz: f32| 8.0 + 0.18 * lx - 0.12 * lz;

        for trench_w in [1.10_f32, 1.25, 1.40] {
            let half_trench = trench_w * 0.5;
            let mut batch = Batch::default();
            for side_s in [-1.0_f32, 1.0] {
                emit_beveled_snowbank_berm(
                    &mut batch,
                    Vec3::ZERO,
                    Quat::IDENTITY,
                    side_s,
                    trench_w,
                    -6.0,
                    5.9,
                    0.30,
                    0.12,
                    snow_tint,
                    sample_ty,
                );
            }
            assert!(
                !batch.positions.is_empty(),
                "beveled snowbank berms must emit geometry"
            );
            assert!(
                batch
                    .surface_quads
                    .iter()
                    .all(|&(_, s)| s == Surface::UpperLimewash),
                "snowbank berms must reuse existing PBR Surface::UpperLimewash handle only"
            );

            // 1. Zero vertices may intrude into the central cleared `1.10..1.40 m` footpath trench.
            for p in &batch.positions {
                assert!(
                    p[0].abs() >= half_trench + 0.015,
                    "berm vertex x={:.3} intruded into cleared footpath trench [-{half_trench:.3}, +{half_trench:.3}]",
                    p[0]
                );
            }

            // 2. Grounded skirts extend strictly below sloped terrain (`<= ty - 0.30 m`).
            let min_rel_y = batch
                .positions
                .iter()
                .map(|p| p[1] - sample_ty(p[0], p[2]))
                .fold(f32::INFINITY, f32::min);
            assert!(
                min_rel_y <= -0.30,
                "beveled snowbank skirt must ground cleanly into sloped terrain (<= -0.30 m), got {min_rel_y:.3} m"
            );

            // 3. Crowned trapezoidal profile: mid-width crest rises well above inner & outer toes.
            let mid_z_pts: Vec<[f32; 3]> = batch
                .positions
                .iter()
                .copied()
                .filter(|p| p[0] > 0.0 && (p[2] - (-6.0)).abs() < 0.15)
                .collect();
            let inner_toe_h = mid_z_pts
                .iter()
                .filter(|p| p[0] < half_trench + 0.08)
                .map(|p| p[1] - sample_ty(p[0], p[2]))
                .fold(f32::NEG_INFINITY, f32::max);
            let crest_h = mid_z_pts
                .iter()
                .filter(|p| (half_trench + 0.35..=half_trench + 0.70).contains(&p[0]))
                .map(|p| p[1] - sample_ty(p[0], p[2]))
                .fold(f32::NEG_INFINITY, f32::max);
            let outer_toe_h = mid_z_pts
                .iter()
                .filter(|p| p[0] > half_trench + 1.12)
                .map(|p| p[1] - sample_ty(p[0], p[2]))
                .fold(f32::NEG_INFINITY, f32::max);
            assert!(
                crest_h > inner_toe_h + 0.14 && crest_h > outer_toe_h + 0.10,
                "snowbank must form a crowned beveled ridge (inner={inner_toe_h:.3}, crest={crest_h:.3}, outer={outer_toe_h:.3})"
            );
        }
    }

    #[test]
    fn tavern_exterior_apron_uses_dressed_limestone_and_cobble_with_matte_poche_caps() {
        let patio_obb = worldgen::OrientedBox {
            center: [55358.69, -270028.18],
            half_extents: [5.95, 1.6],
            angle_rad: 1.1238,
        };
        let bldg_center = [55352.74, -270025.33];
        let mut apron_batch = Batch::default();
        emit_rotated_patio_apron(
            &mut apron_batch,
            patio_obb,
            bldg_center,
            55344.0,
            -270048.0,
            10.0,
            10.2,
            true,
            Lod::Near,
        );
        assert!(apron_batch.has_any_content());
        assert!(
            apron_batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::ResidentialLimestone),
            "tavern apron must include dressed limestone kerb coping & threshold sill"
        );
        assert!(
            apron_batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::TowerDressedStone),
            "tavern apron must include dressed limestone ashlar paving bays"
        );
        assert!(
            apron_batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::ParkSetts),
            "tavern apron must include granite cobble-sett border & corner keystones"
        );
        assert!(
            !apron_batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::FrontageBroomConcrete),
            "tavern apron must not regress to flat grey FrontageBroomConcrete slap-on slab"
        );

        // Verify charcoal poché caps use ultra-matte non-wet `LINDEN_POCHE_SURFACE` (never wet Concrete).
        let mut base = Batch::default();
        let mut cutaway = Batch::default();
        let mut archviz = Batch::default();
        emit_rotated_interior_cell_dual_mode(
            &mut base,
            &mut cutaway,
            &mut archviz,
            Vec3::ZERO,
            Quat::IDENTITY,
            10.0,
            2.0,
            2.0,
            0,
            0,
            4,
            4,
            false,
            color([0.62, 0.44, 0.27], 1.0),
            Surface::LivingParquet,
            color([0.66, 0.42, 0.31], 1.0),
            Surface::StripBrick,
            color([0.90, 0.86, 0.78], 1.0),
            worldgen::ArchitecturalWallSpec::SLIM_DEFAULT,
            |x, z| x == 0 || z == 0,
        );
        assert!(
            cutaway
                .surface_quads
                .iter()
                .any(|&(_, s)| s == LINDEN_POCHE_SURFACE),
            "ISO cutaway charcoal poché top caps must use matte non-wet LINDEN_POCHE_SURFACE"
        );
        assert!(
            !cutaway
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::Concrete),
            "ISO cutaway charcoal poché top caps must not use wet-puddle Surface::Concrete"
        );
    }

    #[test]
    fn recessed_facade_openings_emit_deep_reveals_sloped_sills_and_headers_across_all_genres() {
        assert!(
            (0.16..=0.22).contains(&FACADE_WINDOW_REVEAL_DEPTH_M),
            "reveal depth must sit in [0.16, 0.22] m, got {FACADE_WINDOW_REVEAL_DEPTH_M}"
        );
        assert!(
            (0.04..=0.06).contains(&FACADE_WINDOW_SILL_PROJECTION_M),
            "sloped sill projection must sit in [0.04, 0.06] m, got {FACADE_WINDOW_SILL_PROJECTION_M}"
        );

        let genres = [
            ArchitecturalGenre::BeauxArtsHaussmann,
            ArchitecturalGenre::ArtDeco,
            ArchitecturalGenre::IndustrialHeritage,
            ArchitecturalGenre::MachiyaTimber,
            ArchitecturalGenre::BauhausModern,
        ];
        let hw = 4.0_f32;
        let hd = 3.0_f32;
        let storey_h = 3.0_f32;
        // Skip sides 0, 1, 3 so only side 2 (`+Z` at `z = hd`) emits geometry for clean depth measurement.
        let skip_sides = (1 << 0) | (1 << 1) | (1 << 3);

        for genre in genres {
            let mut batch = Batch::default();
            let mut bulbs = Batch::default();
            draw_facade_openings(
                &mut batch,
                Vec3::ZERO,
                Quat::IDENTITY,
                hw,
                hd,
                0.0,
                2,
                storey_h,
                3, // front is side 3 (skipped), so side 2 emits pure regular window bays
                ParcelUse::Residential,
                genre,
                color([0.78, 0.74, 0.66], 1.0),
                color([0.24, 0.34, 0.42], 1.0),
                skip_sides,
                0x51A7_BEEF,
                0.0,
                &mut bulbs,
            );

            // 1. Recessed `Surface::FacadeGlass` glazing sits at `hd + FACADE_WINDOW_GLASS_OFFSET_M`.
            let glass_zs: Vec<f32> = batch
                .surface_quads
                .iter()
                .filter(|&&(_, s)| s == Surface::FacadeGlass)
                .flat_map(|&(ii, _)| {
                    (ii..ii + 6).map(|k| batch.positions[batch.indices[k] as usize][2])
                })
                .collect();
            assert!(
                !glass_zs.is_empty(),
                "genre {genre:?} must emit recessed Surface::FacadeGlass window panes"
            );
            let glass_z = glass_zs.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            assert!(
                (glass_z - (hd + FACADE_WINDOW_GLASS_OFFSET_M)).abs() < 0.01,
                "genre {genre:?} glazing must stay recessed at wall + {:.3} m, got {:.3}",
                FACADE_WINDOW_GLASS_OFFSET_M,
                glass_z - hd
            );

            // 2. Window-band geometry (`y ∈ [0.85, 2.55]`) must include `>= 0.16 m` deep reveals,
            //    a projecting sloped sill (`>= reveal + 0.04 m`), and an overhead lintel header.
            let win_max_z = batch
                .positions
                .iter()
                .filter(|p| (0.85..=2.55).contains(&p[1]))
                .map(|p| p[2])
                .fold(f32::NEG_INFINITY, f32::max);
            let sill_band_max_z = batch
                .positions
                .iter()
                .filter(|p| (0.55..=1.10).contains(&p[1]))
                .map(|p| p[2])
                .fold(f32::NEG_INFINITY, f32::max);
            let lintel_band_max_z = batch
                .positions
                .iter()
                .filter(|p| (2.15..=2.75).contains(&p[1]))
                .map(|p| p[2])
                .fold(f32::NEG_INFINITY, f32::max);

            let reveal_span = win_max_z - glass_z;
            assert!(
                reveal_span >= 0.16,
                "genre {genre:?} must have >= 0.16 m recessed window reveal depth, got {reveal_span:.3} m"
            );
            assert!(
                sill_band_max_z >= glass_z + FACADE_WINDOW_REVEAL_DEPTH_M + 0.04,
                "genre {genre:?} must emit projecting sloped sill >= 4 cm past jamb face (sill_z={:.3}, glass_z={:.3})",
                sill_band_max_z - hd,
                glass_z - hd
            );
            assert!(
                lintel_band_max_z >= glass_z + FACADE_WINDOW_REVEAL_DEPTH_M + 0.04,
                "genre {genre:?} must emit projecting lintel header above opening (lintel_z={:.3})",
                lintel_band_max_z - hd
            );
        }
    }
}
