//! Stride 2 (`v23b`): Live 3D PBR + ArchViz Showcase Renderer for Synthesized Procedural Interiors
//! (`Report 31` + `Report 32` + `worldgen::interior_program`).
//!
//! Renders ANY [`worldgen::interior_program::SynthesizedInterior`] cleanly on an isolated showcase
//! plinth with zero impact on frozen `v215` world chunks:
//! - Lithology-grounded PBR `Surface` walls, floors, ceilings, and trims (`TowerDressedStone`,
//!   `MillBrick`, `UpperLimewash`, `LivingParquet`, `KitchenQuarry`, `Oak`, `Terrazzo`, `PoolWater`,
//!   `FacadeGlass`, `Slate`, `Sheet`).
//! - Cutaway-aware shells: isometric cutaway lowers the camera-facing walls to `0.55 m` sills with
//!   dark charcoal poché caps so every zone is readable; `ArchVizPerspective` encloses all 4 walls
//!   and adds beams/ceilings (or curved barrel-vault ribs for the Victorian Railway Arch!), keeping
//!   `is_open_sky` sunken courtyards genuinely open to the sky.
//! - Grounded catalog `.glb` furniture (`grounded_prop_y`) + custom functional hero assemblies
//!   (glowing masonry bread oven + flue, recessed turquoise rainwater cistern, freestanding slatted
//!   oak acoustic sound-cube, 3-tier backlit south hydroponic racks, overhanging timber mezzanine
//!   pods, ladders, cellar trapdoor hatch, and split multi-occupant wet pods).

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;
use worldgen::Point;
use worldgen::interior_program::{
    CardinalSide, InteriorEdgeKind, InteriorPropKind, InteriorZoneRole, SynthesizedInterior,
    preset_alpine_bakers_refuge, preset_desert_botanist_riad, preset_micro_cellist_sound_cube,
    preset_railway_arch_family_reuse, preset_tinkerer_workshop_loft,
};
use worldgen::region::LithologyKind;
use worldgen::storeys::SubDeckLayer;

use super::{Batch, ImportedFixture, Surface, ViewAssets, color};
use crate::scene_kit::fixture_catalog::grounded_prop_y;
use crate::{Expedition, ground};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ProcInteriorPreset {
    AlpineRefuge,
    DesertRiad,
    CellistCube,
    TinkererLoft,
    RailwayArchReuse,
}

impl ProcInteriorPreset {
    pub fn from_visit_name(name: &str) -> Option<Self> {
        match name {
            "proc-alpine-refuge" => Some(Self::AlpineRefuge),
            "proc-desert-riad" => Some(Self::DesertRiad),
            "proc-cellist-cube" => Some(Self::CellistCube),
            "proc-tinkerer-loft" => Some(Self::TinkererLoft),
            "proc-arch-reuse" => Some(Self::RailwayArchReuse),
            _ => None,
        }
    }

    pub fn synthesize(self) -> SynthesizedInterior {
        match self {
            Self::AlpineRefuge => preset_alpine_bakers_refuge(),
            Self::DesertRiad => preset_desert_botanist_riad(),
            Self::CellistCube => preset_micro_cellist_sound_cube(),
            Self::TinkererLoft => preset_tinkerer_workshop_loft(),
            Self::RailwayArchReuse => preset_railway_arch_family_reuse(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ProcInteriorShowcaseConfig {
    pub preset: ProcInteriorPreset,
    pub anchor: Point,
    pub base_y: f32,
}

#[derive(Resource, Default)]
struct ProcInteriorSpawnState {
    spawned: bool,
    last_archviz: bool,
    root: Option<Entity>,
}

pub struct ProcInteriorShowcasePlugin;

impl Plugin for ProcInteriorShowcasePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProcInteriorSpawnState>().add_systems(
            PostUpdate,
            sync_proc_interior_showcase
                .run_if(resource_exists::<Expedition>)
                .run_if(resource_exists::<ViewAssets>),
        );
    }
}

/// Convert local interior `(x, y)` tile coordinates (`x in 0..w, y in 0..d`, where `y=0` is South)
/// into local Bevy 3D world offset centered nicely around the showcase anchor.
#[inline]
fn tile_center(w: i32, d: i32, pt: Point, y_m: f32) -> Vec3 {
    // South (`y=0`) maps to `+Z` (front toward default isometric SE/SW viewer);
    // North (`y=d-1`) maps to `-Z` (back wall).
    let lx = (pt.x as f32 + 0.5) - (w as f32 * 0.5);
    let lz = (d as f32 * 0.5) - (pt.y as f32 + 0.5);
    Vec3::new(lx, y_m, lz)
}

fn add_glb(batch: &mut Batch, path: &'static str, pos: Vec3, yaw: f32, scale: f32) {
    let y = pos.y + grounded_prop_y(0.0, path) * scale;
    batch.imported_fittings.push(ImportedFixture {
        path,
        pose: Transform::from_translation(Vec3::new(pos.x, y, pos.z))
            .with_rotation(Quat::from_rotation_y(yaw))
            .with_scale(Vec3::splat(scale)),
    });
}

fn sync_proc_interior_showcase(
    mut commands: Commands,
    expedition: Res<Expedition>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut state: ResMut<ProcInteriorSpawnState>,
) {
    let Some(cfg) = expedition.proc_interior else {
        return;
    };
    let archviz = expedition.is_archviz();
    if state.spawned && state.last_archviz == archviz {
        return;
    }
    if let Some(old) = state.root.take() {
        commands.entity(old).despawn();
    }

    let interior = cfg.preset.synthesize();
    let origin_world = Vec3::new(
        cfg.anchor.x as f32 - ground(expedition.render_origin).x,
        cfg.base_y,
        cfg.anchor.y as f32 - ground(expedition.render_origin).z,
    );

    let root = commands
        .spawn((
            Name::new(format!("ProcInteriorShowcase_{}", interior.case_id)),
            Transform::from_translation(origin_world),
            Visibility::Visible,
        ))
        .id();

    let (mut batch, mut bulbs, light_positions) = build_proc_interior_meshes(&interior, archviz);
    batch.prebuild(assets.live.is_some(), cfg.anchor);
    bulbs.prebuild(assets.live.is_some(), cfg.anchor);
    let _ = batch.spawn(&mut commands, &mut meshes, &assets, root);
    let _ = bulbs.spawn(&mut commands, &mut meshes, &assets, root);

    for (pos, intensity, color_rgb) in light_positions {
        commands.spawn((
            PointLight {
                color: Color::srgb(color_rgb[0], color_rgb[1], color_rgb[2]),
                intensity,
                range: 20.0,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(pos),
            ChildOf(root),
        ));
    }

    state.root = Some(root);
    state.spawned = true;
    state.last_archviz = archviz;
}

/// Bespoke eye-level 2-point ArchViz camera pose inside a [`ProcInteriorShowcaseConfig`].
/// Selects the clearest walkable tile inside `LivingDining` furthest from interior partition walls
/// and aims diagonally toward the archetype's hero emergent feature (oven/loft, sunken cistern,
/// slatted oak sound-cube, double-height workshop pods, or curved railway-arch vault).
pub fn proc_interior_archviz_pose(
    cfg: ProcInteriorShowcaseConfig,
    expedition: &Expedition,
) -> Transform {
    let interior = cfg.preset.synthesize();
    let w = interior.shell.inner_w;
    let d = interior.shell.inner_d;
    let base = Vec3::new(
        cfg.anchor.x as f32 - ground(expedition.render_origin).x,
        cfg.base_y,
        cfg.anchor.y as f32 - ground(expedition.render_origin).z,
    );
    let eye_h = expedition.archviz_eye_height_m.clamp(1.25, 1.85);
    let orbit_rad = if expedition.camera_orbit_deg.abs() > 0.01 {
        let t = (expedition.camera_orbit_elapsed / 12.0).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        smooth * expedition.camera_orbit_deg.to_radians()
    } else {
        0.0
    };

    // Identify hero target zone per archetype
    let hero_zone = interior
        .zones
        .iter()
        .find(|z| {
            matches!(
                (cfg.preset, z.role),
                (ProcInteriorPreset::AlpineRefuge, InteriorZoneRole::HearthCore)
                    | (ProcInteriorPreset::DesertRiad, InteriorZoneRole::CisternCourt)
                    | (ProcInteriorPreset::CellistCube, InteriorZoneRole::VocationBooth)
                    | (ProcInteriorPreset::TinkererLoft, InteriorZoneRole::VocationBooth)
            )
        })
        .or_else(|| {
            interior
                .zones
                .iter()
                .find(|z| z.role == InteriorZoneRole::LivingDining)
        });

    let target_local = if let Some(hz) = hero_zone
        && !hz.cells.is_empty()
    {
        let n = hz.cells.len() as f32;
        let sum = hz
            .cells
            .iter()
            .fold(Vec3::ZERO, |acc, &c| acc + tile_center(w, d, c, 0.0));
        let avg = sum / n;
        let ty = match cfg.preset {
            ProcInteriorPreset::DesertRiad => 0.85,
            ProcInteriorPreset::TinkererLoft | ProcInteriorPreset::RailwayArchReuse => 1.75,
            _ => 1.45,
        };
        Vec3::new(avg.x, ty, avg.z)
    } else {
        Vec3::new(0.0, 1.45, 0.0)
    };

    // Collect non-open interior wall segments + ladders so the eye never grazes a wall or rung.
    let mut wall_midpoints: Vec<Vec2> = interior
        .floor_edges
        .iter()
        .filter(|e| !matches!(e.kind, InteriorEdgeKind::Open | InteriorEdgeKind::Door))
        .map(|e| {
            let pa = tile_center(w, d, e.a, 0.0);
            let pb = tile_center(w, d, e.b, 0.0);
            Vec2::new(0.5 * (pa.x + pb.x), 0.5 * (pa.z + pb.z))
        })
        .collect();
    for portal in &interior.vertical_portals {
        let p0 = tile_center(w, d, portal.from.point, 0.0);
        let p1 = tile_center(w, d, portal.to.point, 0.0);
        wall_midpoints.push(Vec2::new(0.5 * (p0.x + p1.x), 0.5 * (p0.z + p1.z)));
    }

    let hall_cells: Vec<Point> = interior
        .zones
        .iter()
        .find(|z| z.role == InteriorZoneRole::LivingDining)
        .map(|z| z.cells.clone())
        .unwrap_or_else(|| vec![Point::new(w / 2, 1)]);

    let best_cell = hall_cells
        .iter()
        .copied()
        .max_by(|&a, &b| {
            let score = |pt: Point| -> f32 {
                let c = tile_center(w, d, pt, 0.0);
                let c2 = Vec2::new(c.x, c.z);
                let dist_target = c2.distance(Vec2::new(target_local.x, target_local.z));
                let wall_clr = wall_midpoints
                    .iter()
                    .map(|wm| c2.distance(*wm))
                    .fold(3.0_f32, f32::min);
                // Prefer open hall cells with >= 0.85 m partition clearance and rich 2.4..5.5 m depth!
                let depth_bonus = if (1.8..=6.2).contains(&dist_target) {
                    dist_target * 1.15
                } else {
                    dist_target * 0.4
                };
                let edge_margin = (pt.x.min(w - 1 - pt.x).min(pt.y.min(d - 1 - pt.y))) as f32;
                wall_clr * 2.6 + depth_bonus + edge_margin * 0.35
            };
            score(a).total_cmp(&score(b))
        })
        .unwrap_or_else(|| Point::new(w / 2, 1));

    let mut local_eye = tile_center(w, d, best_cell, eye_h);
    // Pull 0.20 m toward the target center so outer perimeter walls never graze camera corners.
    let horiz = Vec2::new(target_local.x - local_eye.x, target_local.z - local_eye.z);
    if horiz.length() > 1.2 {
        let dir = horiz.normalize();
        local_eye.x += dir.x * 0.22;
        local_eye.z += dir.y * 0.22;
    }

    let eye = base + local_eye;
    let target = base + target_local;
    let delta = target - eye;
    let auto_yaw = (-delta.x).atan2(-delta.z);
    let yaw = expedition
        .archviz_yaw_deg
        .map_or(auto_yaw, f32::to_radians)
        + orbit_rad;
    let pitch = expedition.archviz_pitch_deg.clamp(-25.0, 25.0).to_radians();
    Transform::from_translation(eye).with_rotation(Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0))
}

#[allow(clippy::too_many_lines)]
fn build_proc_interior_meshes(
    interior: &SynthesizedInterior,
    archviz: bool,
) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights: Vec<(Vec3, f32, [f32; 3])> = Vec::new();

    let w = interior.shell.inner_w;
    let d = interior.shell.inner_d;
    let wf = w as f32;
    let df = d as f32;
    let ceil_h = interior.shell.ceiling_h_m;
    let wall_t = interior.shell.wall_thickness_m.clamp(0.22, 0.46);
    let is_arch_vault = interior.shell.shell_id.contains("railway_arch");

    // Lithology-driven architectural PBR palette!
    let (ext_surface, ext_tint, int_surface, int_tint, floor_surface, floor_tint, wood_tint) =
        match interior.shell.lithology {
            LithologyKind::Granite => (
                Surface::TowerDressedStone,
                color([0.48, 0.50, 0.52], 1.0),
                Surface::UpperLimewash,
                color([0.85, 0.81, 0.74], 1.0),
                Surface::LivingParquet,
                color([0.62, 0.48, 0.34], 1.0),
                color([0.52, 0.36, 0.22], 1.0),
            ),
            LithologyKind::Sandstone => (
                Surface::UpperLimewash,
                color([0.84, 0.72, 0.55], 1.0),
                Surface::UpperLimewash,
                color([0.90, 0.82, 0.69], 1.0),
                Surface::KitchenQuarry,
                color([0.74, 0.56, 0.42], 1.0),
                color([0.46, 0.30, 0.18], 1.0),
            ),
            LithologyKind::Basalt => (
                Surface::TowerDressedStone,
                color([0.32, 0.34, 0.38], 1.0),
                Surface::UpperLimewash,
                color([0.86, 0.85, 0.82], 1.0),
                Surface::LivingParquet,
                color([0.68, 0.55, 0.39], 1.0),
                color([0.58, 0.42, 0.24], 1.0),
            ),
            LithologyKind::Shale => (
                Surface::MillBrick,
                color([0.58, 0.34, 0.26], 1.0),
                Surface::MillBrick,
                color([0.62, 0.38, 0.30], 1.0),
                Surface::Terrazzo,
                color([0.56, 0.55, 0.53], 1.0),
                color([0.40, 0.28, 0.18], 1.0),
            ),
            _ => (
                Surface::ResidentialLimestone,
                color([0.76, 0.73, 0.66], 1.0),
                Surface::UpperLimewash,
                color([0.88, 0.86, 0.82], 1.0),
                Surface::LivingParquet,
                color([0.64, 0.50, 0.36], 1.0),
                color([0.48, 0.34, 0.22], 1.0),
            ),
        };

    let poche_cap = color([0.14, 0.15, 0.17], 1.0);
    let steel_dark = color([0.18, 0.20, 0.23], 1.0);
    let hearth_brick = color([0.68, 0.32, 0.20], 1.0);
    let fire_glow = color([1.0, 0.68, 0.24], 1.0);
    let grow_glow = color([0.92, 0.98, 0.86], 1.0);
    let cistern_water = color([0.14, 0.80, 0.88], 1.0);
    let tile_wet = color([0.76, 0.82, 0.84], 1.0);
    let linen_white = color([0.90, 0.88, 0.83], 1.0);
    let sage_leaf = color([0.24, 0.52, 0.28], 1.0);
    let glass_tint = color([0.72, 0.86, 0.94], 1.0);
    let lamp_warm = color([1.0, 0.85, 0.56], 1.0);

    // 1. Ground Showcase Plinth Apron (recessed cleanly below `y = -0.02` for zero floor z-fighting!)
    batch.surface_box(
        Vec3::new(0.0, -0.49, 0.0),
        Vec3::new(wf + 3.2, 0.90, df + 3.2),
        color([0.36, 0.38, 0.40], 1.0),
        Surface::ParkSetts,
    );
    // Warm timber/stone threshold welcome mat outside street door!
    let door_outer = tile_center(w, d, interior.shell.street_door, 0.03) + Vec3::Z * 0.85;
    batch.surface_box(
        door_outer,
        Vec3::new(1.15, 0.06, 0.72),
        color([0.46, 0.36, 0.26], 1.0),
        Surface::ResidentialLimestone,
    );

    // 2. Per-Zone Floor Slabs Across All 3D SubDeckLayers!
    for z in &interior.zones {
        if z.role == InteriorZoneRole::StoragePlinth {
            // Pull-out timber storage drawer tucked cleanly under the raised plinth!
            for &c in &z.cells {
                let cp = tile_center(w, d, c, 0.46);
                batch.surface_box(cp, Vec3::new(0.92, 0.88, 0.92), wood_tint, Surface::Oak);
            }
            continue;
        }
        let (surf, tint, thick) = match z.role {
            InteriorZoneRole::CisternCourt => (Surface::PoolWater, cistern_water, 0.22),
            InteriorZoneRole::BathWc
            | InteriorZoneRole::BathWc2
            | InteriorZoneRole::BathShower
            | InteriorZoneRole::BathShower2
            | InteriorZoneRole::Vanity => (Surface::Terrazzo, tile_wet, 0.14),
            InteriorZoneRole::Kitchen | InteriorZoneRole::HearthCore => (
                Surface::KitchenQuarry,
                color([0.62, 0.54, 0.46], 1.0),
                0.14,
            ),
            InteriorZoneRole::CellarLarder => (
                Surface::TowerDressedStone,
                color([0.40, 0.40, 0.42], 1.0),
                0.20,
            ),
            _ if z.layer == SubDeckLayer::Mezzanine => (Surface::Oak, wood_tint, 0.18),
            _ => (floor_surface, floor_tint, 0.14),
        };

        for &c in &z.cells {
            if z.role == InteriorZoneRole::CisternCourt {
                // Recessed stone basin floor (`-0.55 m`) + bright shimmering turquoise water (`-0.08 m`)!
                let base_c = tile_center(w, d, c, z.elevation_m);
                batch.surface_box(
                    base_c,
                    Vec3::new(1.0, 0.24, 1.0),
                    color([0.58, 0.56, 0.50], 1.0),
                    Surface::ResidentialLimestone,
                );
                batch.surface_box(
                    tile_center(w, d, c, -0.08),
                    Vec3::new(0.96, 0.08, 0.96),
                    cistern_water,
                    Surface::PoolWater,
                );
            } else {
                let cp = tile_center(w, d, c, z.elevation_m - thick * 0.5 + 0.02);
                batch.surface_box(cp, Vec3::new(1.0, thick, 1.0), tint, surf);
            }
        }

        // Mezzanine safety balustrade + structural timber/steel joists supporting overhanging loft pods!
        if z.layer == SubDeckLayer::Mezzanine && !z.cells.is_empty() {
            let min_x = z.cells.iter().map(|c| c.x).min().unwrap_or(0);
            let max_x = z.cells.iter().map(|c| c.x).max().unwrap_or(0);
            let min_y = z.cells.iter().map(|c| c.y).min().unwrap_or(0);
            let max_y = z.cells.iter().map(|c| c.y).max().unwrap_or(0);
            let p0 = tile_center(w, d, Point::new(min_x, min_y), z.elevation_m);
            let p1 = tile_center(w, d, Point::new(max_x, max_y), z.elevation_m);
            let span_x = (max_x - min_x + 1) as f32;
            let span_z = (max_y - min_y + 1) as f32;
            let mid = (p0 + p1) * 0.5;
            // Structural steel/oak rim beam underneath mezzanine edge.
            batch.surface_box(
                mid - Vec3::Y * 0.14,
                Vec3::new(span_x + 0.08, 0.14, span_z + 0.08),
                steel_dark,
                Surface::Sheet,
            );
            // Front oak safety rail (`+Z` side facing hall).
            let rail_z = mid.z + span_z * 0.5 - 0.06;
            batch.surface_box(
                Vec3::new(mid.x, z.elevation_m + 0.62, rail_z),
                Vec3::new(span_x, 0.08, 0.08),
                wood_tint,
                Surface::Oak,
            );
            for bx in min_x..=max_x {
                let bp = tile_center(w, d, Point::new(bx, min_y), z.elevation_m);
                batch.surface_box(
                    Vec3::new(bp.x, z.elevation_m + 0.31, rail_z),
                    Vec3::new(0.06, 0.62, 0.06),
                    wood_tint,
                    Surface::Oak,
                );
            }
            // Corner support columns down to floor if not resting directly atop Sound-Cube / Hearth!
            let over_booth_or_hearth = interior.zones.iter().any(|oz| {
                matches!(
                    oz.role,
                    InteriorZoneRole::VocationBooth | InteriorZoneRole::HearthCore
                ) && oz.cells.iter().any(|c| z.cells.contains(c))
            });
            if !over_booth_or_hearth {
                for &(cx, cz) in &[
                    (mid.x - span_x * 0.46, mid.z + span_z * 0.46),
                    (mid.x + span_x * 0.46, mid.z + span_z * 0.46),
                ] {
                    batch.surface_box(
                        Vec3::new(cx, z.elevation_m * 0.5, cz),
                        Vec3::new(0.14, z.elevation_m, 0.14),
                        steel_dark,
                        Surface::Sheet,
                    );
                }
            }
        }
    }

    // 3. Exterior Perimeter Walls (Cutaway Sills in Iso vs Full-Height + Ceiling/Vault in ArchViz!)
    let mut win_set: Vec<(CardinalSide, i32)> = interior.shell.window_edges.clone();
    win_set.sort_unstable();
    let has_win = |side: CardinalSide, idx: i32| win_set.binary_search(&(side, idx)).is_ok();

    let north_h = ceil_h;
    let west_h = ceil_h;
    let south_h = if archviz { ceil_h } else { 0.58 };
    let east_h = if archviz { ceil_h } else { 0.58 };

    // North (`y = d - 1`, `-Z`) and South (`y = 0`, `+Z`) exterior walls tile-by-tile
    for x in 0..w {
        let cx = (x as f32 + 0.5) - wf * 0.5;
        // North wall (always full height)
        let nz = -df * 0.5 - wall_t * 0.5;
        if has_win(CardinalSide::North, x) {
            // Sill + lintel + glazed window!
            batch.surface_box(
                Vec3::new(cx, 0.45, nz),
                Vec3::new(1.0, 0.90, wall_t),
                ext_tint,
                ext_surface,
            );
            batch.surface_box(
                Vec3::new(cx, 1.65, nz),
                Vec3::new(0.92, 1.50, 0.08),
                glass_tint,
                Surface::FacadeGlass,
            );
            batch.surface_box(
                Vec3::new(cx, 2.40 + (north_h - 2.40) * 0.5, nz),
                Vec3::new(1.0, (north_h - 2.40).max(0.35), wall_t),
                ext_tint,
                ext_surface,
            );
        } else {
            batch.surface_box(
                Vec3::new(cx, north_h * 0.5, nz),
                Vec3::new(1.0, north_h, wall_t),
                int_tint,
                int_surface,
            );
            batch.surface_box(
                Vec3::new(cx, north_h * 0.5, nz - wall_t * 0.35),
                Vec3::new(1.02, north_h, wall_t * 0.35),
                ext_tint,
                ext_surface,
            );
        }
        // South wall (street door opening + south glazing + cutaway sill in iso)
        let sz = df * 0.5 + wall_t * 0.5;
        let is_door = interior.shell.street_door == Point::new(x, 0);
        if is_door {
            if archviz {
                batch.surface_box(
                    Vec3::new(cx, 1.15, sz),
                    Vec3::new(0.90, 2.30, 0.10),
                    wood_tint,
                    Surface::DoorTimber,
                );
                batch.surface_box(
                    Vec3::new(cx, 2.30 + (south_h - 2.30) * 0.5, sz),
                    Vec3::new(1.0, (south_h - 2.30).max(0.3), wall_t),
                    ext_tint,
                    ext_surface,
                );
            }
        } else if archviz && has_win(CardinalSide::South, x) {
            batch.surface_box(
                Vec3::new(cx, 0.42, sz),
                Vec3::new(1.0, 0.84, wall_t),
                ext_tint,
                ext_surface,
            );
            batch.surface_box(
                Vec3::new(cx, 1.65, sz),
                Vec3::new(0.94, 1.62, 0.08),
                glass_tint,
                Surface::FacadeGlass,
            );
            batch.surface_box(
                Vec3::new(cx, 2.46 + (south_h - 2.46) * 0.5, sz),
                Vec3::new(1.0, (south_h - 2.46).max(0.3), wall_t),
                ext_tint,
                ext_surface,
            );
        } else {
            batch.surface_box(
                Vec3::new(cx, south_h * 0.5, sz),
                Vec3::new(1.0, south_h, wall_t),
                ext_tint,
                ext_surface,
            );
            if !archviz {
                batch.surface_box(
                    Vec3::new(cx, south_h + 0.03, sz),
                    Vec3::new(1.02, 0.06, wall_t + 0.02),
                    poche_cap,
                    Surface::Sheet,
                );
            }
        }
    }

    // West (`-X`) and East (`+X`) exterior walls
    for y in 0..d {
        let cz = df * 0.5 - (y as f32 + 0.5);
        let wx = -wf * 0.5 - wall_t * 0.5;
        let ex = wf * 0.5 + wall_t * 0.5;
        if has_win(CardinalSide::West, y) {
            batch.surface_box(
                Vec3::new(wx, 0.45, cz),
                Vec3::new(wall_t, 0.90, 1.0),
                ext_tint,
                ext_surface,
            );
            batch.surface_box(
                Vec3::new(wx, 1.65, cz),
                Vec3::new(0.08, 1.50, 0.92),
                glass_tint,
                Surface::FacadeGlass,
            );
            batch.surface_box(
                Vec3::new(wx, 2.40 + (west_h - 2.40) * 0.5, cz),
                Vec3::new(wall_t, (west_h - 2.40).max(0.35), 1.0),
                ext_tint,
                ext_surface,
            );
        } else {
            batch.surface_box(
                Vec3::new(wx, west_h * 0.5, cz),
                Vec3::new(wall_t, west_h, 1.0),
                int_tint,
                int_surface,
            );
        }
        batch.surface_box(
            Vec3::new(ex, east_h * 0.5, cz),
            Vec3::new(wall_t, east_h, 1.0),
            ext_tint,
            ext_surface,
        );
        if !archviz {
            batch.surface_box(
                Vec3::new(ex, east_h + 0.03, cz),
                Vec3::new(wall_t + 0.02, 0.06, 1.02),
                poche_cap,
                Surface::Sheet,
            );
        }
    }
    // Poché top caps on full-height North & West cutaway walls in Isometric mode!
    if !archviz {
        batch.surface_box(
            Vec3::new(0.0, north_h + 0.04, -df * 0.5 - wall_t * 0.5),
            Vec3::new(wf + wall_t * 2.0, 0.08, wall_t + 0.04),
            poche_cap,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(-wf * 0.5 - wall_t * 0.5, west_h + 0.04, 0.0),
            Vec3::new(wall_t + 0.04, 0.08, df + wall_t * 2.0),
            poche_cap,
            Surface::Sheet,
        );
    }

    // ArchViz Full Ceiling Slab & Timber Rafters (or Curved Brick Barrel-Vault for Victorian Railway Arch!)
    if is_arch_vault {
        // Real 10-segment curved brick barrel-vault roof curving over the 4x11 m Victorian Railway Arch!
        let spring_y = 2.25_f32;
        let radius = wf * 0.5 + wall_t * 0.35;
        let segs = if archviz { 10usize } else { 5 }; // Partial cutaway vault in iso!
        for i in 0..segs {
            let a0 = PI * (1.0 - i as f32 / 10.0);
            let a1 = PI * (1.0 - (i + 1) as f32 / 10.0);
            let am = 0.5 * (a0 + a1);
            let x = radius * am.cos();
            let y = spring_y + (ceil_h - spring_y) * am.sin();
            let seg_w = radius * (PI / 10.0) + 0.08;
            batch.surface_oriented_box(
                Vec3::new(x, y, 0.0),
                Vec3::new(seg_w, 0.28, df + wall_t * 2.0),
                Quat::from_rotation_z(am - FRAC_PI_2),
                ext_tint,
                Surface::MillBrick,
            );
        }
    } else if archviz {
        // Leave `CisternCourt` tiles genuinely OPEN TO THE SKY (`is_open_sky == true`)!
        let open_sky_tiles: Vec<Point> = interior
            .zones
            .iter()
            .filter(|z| z.is_open_sky)
            .flat_map(|z| z.cells.iter().copied())
            .collect();
        for x in 0..w {
            for y in 0..d {
                let pt = Point::new(x, y);
                if open_sky_tiles.contains(&pt) {
                    continue;
                }
                let cp = tile_center(w, d, pt, ceil_h + 0.12);
                batch.surface_box(cp, Vec3::new(1.02, 0.24, 1.02), int_tint, Surface::UpperLimewash);
            }
        }
        // Exposed architectural timber ceiling joists.
        for by in (1..d).step_by(2) {
            let cz = df * 0.5 - (by as f32 + 0.5);
            batch.surface_box(
                Vec3::new(0.0, ceil_h - 0.10, cz),
                Vec3::new(wf, 0.18, 0.16),
                wood_tint,
                Surface::Oak,
            );
        }
    }

    // 4. Thin Interior `FloorEdge` Partitions (Zero Wall-Cell Area Loss!)
    for fe in &interior.floor_edges {
        if fe.kind == InteriorEdgeKind::Open {
            continue;
        }
        let pa = tile_center(w, d, fe.a, 0.0);
        let pb = tile_center(w, d, fe.b, 0.0);
        let mid = (pa + pb) * 0.5;
        let along_z = fe.a.x != fe.b.x;
        let (h, thick, tint, surf) = match fe.kind {
            InteriorEdgeKind::AcousticWall => (2.15, 0.14, wood_tint, Surface::Oak),
            InteriorEdgeKind::ThermalFlue => (2.50, 0.16, hearth_brick, Surface::MillBrick),
            InteriorEdgeKind::Door => (if archviz { 2.40 } else { 1.45 }, 0.09, wood_tint, Surface::DoorTimber),
            _ => (if archviz { 2.55 } else { 1.85 }, 0.10, int_tint, int_surface),
        };
        if fe.kind == InteriorEdgeKind::Door {
            // Draw framed open doorway header + jamb posts so circulation reads cleanly!
            let sz = if along_z {
                Vec3::new(thick, 0.34, 0.96)
            } else {
                Vec3::new(0.96, 0.34, thick)
            };
            batch.surface_box(Vec3::new(mid.x, h - 0.17, mid.z), sz, wood_tint, Surface::Oak);
        } else {
            let sz = if along_z {
                Vec3::new(thick, h, 0.98)
            } else {
                Vec3::new(0.98, h, thick)
            };
            batch.surface_box(Vec3::new(mid.x, h * 0.5, mid.z), sz, tint, surf);
            // Slatted vertical oak acoustic ribs on AcousticBoxInBox walls!
            if fe.kind == InteriorEdgeKind::AcousticWall {
                for s in -2..=2 {
                    let off = s as f32 * 0.18;
                    let rp = if along_z {
                        Vec3::new(mid.x, h * 0.5, mid.z + off)
                    } else {
                        Vec3::new(mid.x + off, h * 0.5, mid.z)
                    };
                    batch.surface_box(rp, Vec3::new(0.18, h - 0.08, 0.07), wood_tint, Surface::Oak);
                }
            }
        }
    }

    // 5. Fixed Structural Grid Columns (Adaptive Reuse Shells!)
    for &col in &interior.shell.fixed_columns {
        let cp = tile_center(w, d, col, ceil_h * 0.5);
        batch.surface_box(
            cp,
            Vec3::new(0.42, ceil_h, 0.42),
            steel_dark,
            Surface::TowerDressedStone,
        );
    }

    // 6. Signature Hero Assemblies + Catalog `.glb` Furniture Props Per Zone!
    // Calibrate indoor illumination cleanly against Bevy's daylight physical EV100 exposure so
    // enclosed ArchViz rooms are magazine-bright without blowing out open isometric cutaways!
    let light_scale = if archviz { 34.0_f32 } else { 3.2_f32 };
    // Add crisp sunlit interior bounce fill right inside the glazed south/north facade in ArchViz.
    if archviz {
        lights.push((
            Vec3::new(0.0, (ceil_h - 0.55).max(2.3), df * 0.34),
            2_800_000.0,
            [1.0, 0.96, 0.88],
        ));
        lights.push((
            Vec3::new(0.0, (ceil_h - 0.55).max(2.3), -df * 0.28),
            2_200_000.0,
            [1.0, 0.92, 0.78],
        ));
    }
    for z in &interior.zones {
        let base_y = z.elevation_m;
        // Zone ambient ceiling/hearth warm light + visible pendant bulb!
        if let Some(&mid_tile) = z.cells.get(z.cells.len() / 2)
            && matches!(
                z.role,
                InteriorZoneRole::LivingDining
                    | InteriorZoneRole::HearthCore
                    | InteriorZoneRole::VocationBooth
                    | InteriorZoneRole::CisternCourt
                    | InteriorZoneRole::Sleep
                    | InteriorZoneRole::Kitchen
            )
        {
            let lp = tile_center(w, d, mid_tile, (base_y + 2.35).min(ceil_h - 0.38));
            let (base_lumens, rgb) = match z.role {
                InteriorZoneRole::HearthCore => (95_000.0, [1.0, 0.72, 0.38]),
                InteriorZoneRole::CisternCourt => (70_000.0, [0.85, 0.96, 1.0]),
                _ => (65_000.0, [1.0, 0.90, 0.74]),
            };
            if archviz && z.layer == SubDeckLayer::Ground && !z.is_open_sky {
                bulbs.box_at(lp + Vec3::Y * 0.14, Vec3::new(0.22, 0.12, 0.22), lamp_warm);
            }
            lights.push((lp, base_lumens * light_scale, rgb));
        }

        // Acoustic Sound-Cube roof slab (`y = 2.10 m`) creating the walkable loft nest deck!
        if z.role == InteriorZoneRole::VocationBooth && !z.cells.is_empty() {
            for &c in &z.cells {
                let rp = tile_center(w, d, c, 2.08);
                batch.surface_box(rp, Vec3::new(1.0, 0.14, 1.0), wood_tint, Surface::Oak);
            }
        }

        // Sunken Cistern Courtyard perimeter mashrabiya cedar colonnade posts!
        if z.role == InteriorZoneRole::CisternCourt && !z.cells.is_empty() {
            let min_x = z.cells.iter().map(|c| c.x).min().unwrap_or(0);
            let max_x = z.cells.iter().map(|c| c.x).max().unwrap_or(0);
            let min_y = z.cells.iter().map(|c| c.y).min().unwrap_or(0);
            let max_y = z.cells.iter().map(|c| c.y).max().unwrap_or(0);
            for &(px, py) in &[
                (min_x, min_y),
                (max_x, min_y),
                (min_x, max_y),
                (max_x, max_y),
            ] {
                let cp = tile_center(w, d, Point::new(px, py), ceil_h * 0.5);
                batch.surface_box(
                    cp + Vec3::new(0.42, 0.0, 0.42),
                    Vec3::new(0.14, ceil_h, 0.14),
                    wood_tint,
                    Surface::Oak,
                );
            }
        }

        for prop in &z.props {
            let pos = tile_center(w, d, prop.tile, base_y + 0.01);
            match prop.kind {
                InteriorPropKind::MasonryHearthOven => {
                    // Hero Central Masonry Bread Oven + Glowing Firebox + Chimney Flue piercing Loft!
                    batch.surface_box(
                        pos + Vec3::Y * 0.78,
                        Vec3::new(0.92, 1.56, 0.92),
                        hearth_brick,
                        Surface::MillBrick,
                    );
                    batch.surface_box(
                        pos + Vec3::new(0.0, 0.95, 0.46),
                        Vec3::new(0.46, 0.42, 0.08),
                        steel_dark,
                        Surface::Sheet,
                    );
                    bulbs.box_at(
                        pos + Vec3::new(0.0, 0.92, 0.49),
                        Vec3::new(0.32, 0.28, 0.08),
                        fire_glow,
                    );
                    // Tall stone chimney flue rising right up through the mezzanine loft!
                    batch.surface_box(
                        pos + Vec3::Y * (ceil_h * 0.55),
                        Vec3::new(0.44, ceil_h + 0.4, 0.44),
                        color([0.44, 0.44, 0.46], 1.0),
                        Surface::TowerDressedStone,
                    );
                }
                InteriorPropKind::FirewoodRack => {
                    batch.surface_box(
                        pos + Vec3::Y * 0.45,
                        Vec3::new(0.74, 0.86, 0.36),
                        wood_tint,
                        Surface::Oak,
                    );
                }
                InteriorPropKind::TieredHydroponicRack => {
                    // 3-Tier Open-Frame South Window Hydroponic Food Wall with Lush Herbs & Grow Strips!
                    for side in [-0.36_f32, 0.36] {
                        batch.surface_box(
                            pos + Vec3::new(side, 1.05, 0.0),
                            Vec3::new(0.05, 2.10, 0.36),
                            steel_dark,
                            Surface::Sheet,
                        );
                    }
                    for tier in 0..3 {
                        let ty = 0.45 + tier as f32 * 0.62;
                        batch.surface_box(
                            pos + Vec3::Y * ty,
                            Vec3::new(0.84, 0.10, 0.34),
                            linen_white,
                            Surface::UpperLimewash,
                        );
                        batch.surface_box(
                            pos + Vec3::Y * (ty + 0.14),
                            Vec3::new(0.76, 0.18, 0.28),
                            sage_leaf,
                            Surface::Grass,
                        );
                        bulbs.box_at(
                            pos + Vec3::Y * (ty + 0.46),
                            Vec3::new(0.72, 0.04, 0.06),
                            grow_glow,
                        );
                    }
                    add_glb(&mut batch, "kits/models/houseplant-ficus.glb", pos + Vec3::X * 0.35, 0.0, 0.72);
                }
                InteriorPropKind::SeedBench => {
                    add_glb(&mut batch, "kits/models/houseplant-bonsai.glb", pos, 0.2, 0.85);
                    add_glb(&mut batch, "kits/models/houseplant-evergreen.glb", pos + Vec3::X * -0.25, 0.8, 0.75);
                }
                InteriorPropKind::StoneCisternBasin => {
                    add_glb(&mut batch, "kits/models/houseplant-orange.glb", pos + Vec3::new(0.45, 0.55, 0.45), 0.3, 0.80);
                }
                InteriorPropKind::CourtyardBench => {
                    add_glb(&mut batch, "kits/models/home-activity-rug-madder-kilim.glb", pos + Vec3::new(0.0, 0.55, 0.9), 0.0, 0.90);
                }
                InteriorPropKind::AcousticBaffleDesk => {
                    add_glb(&mut batch, "kits/models/guest-writing-desk.glb", pos, 0.0, 0.85);
                    add_glb(&mut batch, "kits/models/home-activity-desk-lamp.glb", pos + Vec3::Y * 0.76, 0.0, 0.85);
                }
                InteriorPropKind::PracticeChair => {
                    add_glb(&mut batch, "kits/models/home-activity-dining-chair.glb", pos, PI, 0.92);
                }
                InteriorPropKind::Toilet => {
                    add_glb(&mut batch, "kits/models/guest-toilet.glb", pos, 0.0, 0.92);
                }
                InteriorPropKind::Shower => {
                    add_glb(&mut batch, "kits/models/domestic76-bath-shower.glb", pos, 0.0, 0.88);
                }
                InteriorPropKind::Basin | InteriorPropKind::BasinVanity | InteriorPropKind::DoubleBasinVanity => {
                    add_glb(&mut batch, "kits/models/domestic76-bath-vanity.glb", pos, 0.0, 0.90);
                }
                InteriorPropKind::Stove | InteriorPropKind::PrepCounter => {
                    add_glb(&mut batch, "kits/models/kitchen72-pantry-counter.glb", pos, 0.0, 0.90);
                }
                InteriorPropKind::FridgeLarder => {
                    add_glb(&mut batch, "kits/models/home-activity-kitchen-pantry.glb", pos, 0.0, 0.90);
                }
                InteriorPropKind::LoftFutonBed
                | InteriorPropKind::TimberLoftBed
                | InteriorPropKind::MezzanineCot => {
                    add_glb(&mut batch, "kits/models/domestic76-bedroom-cot.glb", pos, FRAC_PI_2, 0.88);
                }
                InteriorPropKind::Bed | InteriorPropKind::StepFreeMurphyBed => {
                    add_glb(&mut batch, "kits/models/guest-hotel-bed.glb", pos, 0.0, 0.88);
                }
                InteriorPropKind::Wardrobe | InteriorPropKind::CompactWardrobe => {
                    add_glb(&mut batch, "kits/models/bedroom132-wardrobe.glb", pos, 0.0, 0.85);
                }
                InteriorPropKind::ReadingLamp => {
                    bulbs.box_at(pos + Vec3::Y * 0.42, Vec3::new(0.18, 0.22, 0.18), lamp_warm);
                }
                InteriorPropKind::CommunalDiningTable | InteriorPropKind::ConvertibleDropLeafTable => {
                    add_glb(&mut batch, "kits/models/home-activity-trestle-table.glb", pos, 0.0, 0.92);
                    add_glb(&mut batch, "kits/models/home-activity-dining-chair.glb", pos + Vec3::Z * 0.68, PI, 0.92);
                    add_glb(&mut batch, "kits/models/home-activity-dining-chair.glb", pos - Vec3::Z * 0.68, 0.0, 0.92);
                }
                InteriorPropKind::VocationBench => {
                    add_glb(&mut batch, "kits/models/frontage139-workbench.glb", pos, 0.0, 0.88);
                }
                InteriorPropKind::OverheadGantryRack => {
                    add_glb(&mut batch, "kits/models/industrial123-rack-timber.glb", pos, 0.0, 0.80);
                }
                InteriorPropKind::CoatRack => {
                    add_glb(&mut batch, "kits/models/bath124-towel-rack.glb", pos, 0.0, 0.90);
                }
                _ => {}
            }
        }
    }

    // 7. Vertical Portals: Timber Ladders to Mezzanine Pods & Brass-Ring Cellar Trapdoor Hatch!
    for portal in &interior.vertical_portals {
        match portal.kind {
            worldgen::storeys::VerticalPortalKind::Ladder => {
                let p_bot = tile_center(w, d, portal.from.point, 0.0);
                let p_top = tile_center(w, d, portal.to.point, SubDeckLayer::Mezzanine.elevation_m());
                let mid = p_bot.lerp(p_top, 0.5);
                let h = SubDeckLayer::Mezzanine.elevation_m();
                for sx in [-0.20_f32, 0.20] {
                    batch.surface_box(
                        Vec3::new(mid.x + sx, h * 0.5, mid.z),
                        Vec3::new(0.06, h + 0.15, 0.06),
                        wood_tint,
                        Surface::Oak,
                    );
                }
                for rung in 1..=6 {
                    let ry = rung as f32 * (h / 7.0);
                    batch.surface_box(
                        Vec3::new(mid.x, ry, mid.z),
                        Vec3::new(0.42, 0.05, 0.05),
                        wood_tint,
                        Surface::Oak,
                    );
                }
            }
            worldgen::storeys::VerticalPortalKind::TrapdoorHatch => {
                let p_hatch = tile_center(w, d, portal.from.point, 0.04);
                batch.surface_box(
                    p_hatch,
                    Vec3::new(0.82, 0.06, 0.82),
                    wood_tint,
                    Surface::DoorTimber,
                );
                batch.surface_box(
                    p_hatch + Vec3::new(0.24, 0.05, 0.0),
                    Vec3::new(0.12, 0.04, 0.12),
                    color([0.74, 0.58, 0.24], 1.0),
                    Surface::Sheet,
                );
            }
            worldgen::storeys::VerticalPortalKind::PlinthStep => {
                let p_step = tile_center(w, d, portal.from.point, 0.26);
                batch.surface_box(p_step, Vec3::new(0.85, 0.52, 0.45), wood_tint, Surface::Oak);
            }
        }
    }

    (batch, bulbs, lights)
}
