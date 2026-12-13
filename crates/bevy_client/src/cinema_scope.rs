//! `v33` Real-Time Bevy `0.20.1` CinemaScope (`2.39:1`) Look-Dev & Continuous `Plan-Séquence`
//! Catmull-Rom 3D Camera Rail Plugin (`Reports 48–49` & Phase 22 Long-Take Translation).
//!
//! Brings Epic Fab / theatrical feature-cinema polish live into `sandbox.exe` without touching
//! default orthographic or standard ArchViz modes:
//! - **`--cinema-scope` / `F4` Live Toggle:**
//!   1. Frames an exact **`2.39:1` CinemaScope** theatrical aperture (`16.5%` top & bottom obsidian
//!      mattes inside `1440×900` = `1440×603`) so oblique `3/4` architectural vistas read like film.
//!   2. Applies Report 48/49 optical **halation `Bloom::NATURAL`** (`intensity: 0.23`, wide low-freq
//!      glow around 34 Edison marquee bulbs, streetlamps & dawn highlights) + punchy **`AgX`**
//!      filmic `ColorGrading` (`post_saturation: 1.12`, rich deep shadows).
//!   3. Automatically switches `--visit rue-de-seine` and `--visit nuclear-twin` to Report 48's
//!      oblique human eye-level `3/4` framing (unless explicit `--camera-yaw` is supplied).
//! - **`--cinema-rail [secs]`:**
//!   Drives a smooth, unbroken, zero-cut **Catmull-Rom 3D Steadicam / Technocrane `Plan-Séquence`**
//!   trajectory directly across multiple lighting & architectural zones (100% deterministic under
//!   `--capture-fixed`!), e.g.:
//!   - `RueDeSeineBlock`: low wet `2K` cobblestones -> backlit *Les Quatre Cents Coups* & 34 Edison
//!     bulbs -> smooth doorway threshold approach to `L3` Konbini -> slow crane reveal of the 1859
//!     Haussmann parallax facade & receding boulevard!
//!   - `NuclearTwin`: foreground bolted stainless main-steam pipes, safety-yellow catwalk & red
//!     gate valves over patchy wet apron -> sweeping Technocrane rise revealing both `2K` formwork
//!     concrete Shield Domes & 145 m Hyperboloid Cooling Towers at golden dawn!
#![warn(clippy::unwrap_used)]

use bevy::{
    camera::Exposure,
    post_process::bloom::Bloom,
    prelude::*,
    render::view::ColorGrading,
};

use crate::assembly_view::proc_interior::ProcInteriorPreset;
use crate::{Expedition, SimSet, ground};

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct CinemaScopeLaunch {
    pub enabled: bool,
    pub rail_duration_s: Option<f32>,
}

#[derive(Resource, Clone, Debug)]
pub struct CinemaScopeState {
    pub enabled: bool,
    pub rail_active: bool,
    pub rail_duration_s: f32,
    pub rail_elapsed_s: f32,
    pub dirty: bool,
}

impl Default for CinemaScopeState {
    fn default() -> Self {
        Self {
            enabled: false,
            rail_active: false,
            rail_duration_s: 12.0,
            rail_elapsed_s: 0.0,
            dirty: true,
        }
    }
}

#[derive(Component)]
struct CinemaLetterboxBar;

/// One 3D keyframe (`eye`, `look_at`, `fov_deg`) along a continuous Catmull-Rom `Plan-Séquence`.
#[derive(Clone, Copy, Debug)]
pub struct RailKeyframe {
    pub eye: Vec3,
    pub target: Vec3,
    pub fov_deg: f32,
}

/// Evaluate a smooth centripetal-style uniform Catmull-Rom spline over `keys` at `u in [0, 1]`.
pub fn eval_catmull_rom_vec3(pts: &[Vec3], u: f32) -> Vec3 {
    let n = pts.len();
    if n == 0 {
        return Vec3::ZERO;
    }
    if n == 1 {
        return pts[0];
    }
    let scaled = u.clamp(0.0, 1.0) * (n - 1) as f32;
    let seg = (scaled.floor() as usize).min(n - 2);
    let t = scaled - seg as f32;

    let p0 = pts[seg.saturating_sub(1)];
    let p1 = pts[seg];
    let p2 = pts[(seg + 1).min(n - 1)];
    let p3 = pts[(seg + 2).min(n - 1)];

    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

/// Curated Report 48 / Phase 22 unbroken 3D `Plan-Séquence` keyframes per showcase preset.
pub fn cinema_rail_keyframes(preset: ProcInteriorPreset) -> &'static [RailKeyframe] {
    static PARIS_RAIL: [RailKeyframe; 5] = [
        // 1. Low oblique macro skimming wet 2K cobblestone puddles & cast-iron bollards (unobstructed!)
        RailKeyframe {
            eye: Vec3::new(-11.40, 1.55, 8.60),
            target: Vec3::new(0.80, 2.55, -0.50),
            fov_deg: 50.0,
        },
        // 2. Gliding past BOTH backlit 35mm cinema posters (Truffaut + Varda), 34 Edison bulbs & café candles
        RailKeyframe {
            eye: Vec3::new(-5.40, 1.72, 6.40),
            target: Vec3::new(0.60, 2.35, -0.60),
            fov_deg: 52.0,
        },
        // 3. Intimate approach toward the glazed L3 Konbini doorway & billowing chef apron
        RailKeyframe {
            eye: Vec3::new(-0.35, 1.65, 2.95),
            target: Vec3::new(1.55, 1.55, -3.60),
            fov_deg: 56.0,
        },
        // 4. Sweeping back out past the lit Konbini corner toward Metro Line 2 & Shasen Seigen Machiya
        RailKeyframe {
            eye: Vec3::new(4.80, 2.35, 7.60),
            target: Vec3::new(-1.80, 3.80, -0.80),
            fov_deg: 52.0,
        },
        // 5. Monumental crane reveal across the full wet Parisian boulevard & Haussmann parallax windows
        RailKeyframe {
            eye: Vec3::new(-9.60, 4.40, 11.40),
            target: Vec3::new(2.20, 4.90, -0.80),
            fov_deg: 50.0,
        },
    ];

    static NUCLEAR_RAIL: [RailKeyframe; 5] = [
        // 1. Low oblique catwalk pass looking cleanly OVER safety-yellow rails & crimson valves across wet dawn apron
        RailKeyframe {
            eye: Vec3::new(-9.20, 2.95, 11.40),
            target: Vec3::new(0.80, 4.40, -4.60),
            fov_deg: 52.0,
        },
        // 2. Tracking beside foreground catwalk past bolted west steam rack toward 2K corrugated turbine hall
        RailKeyframe {
            eye: Vec3::new(-4.40, 3.25, 10.60),
            target: Vec3::new(0.20, 4.80, -5.20),
            fov_deg: 54.0,
        },
        // 3. Sweeping past the illuminated 7/7 NRC/ASME sign & sunlit 2K formwork Shield Domes
        RailKeyframe {
            eye: Vec3::new(2.60, 3.65, 10.80),
            target: Vec3::new(-1.40, 5.40, -5.80),
            fov_deg: 54.0,
        },
        // 4. Turning past the 345 kV switchyard gantry, porcelain bushings & sagging catenary cables
        RailKeyframe {
            eye: Vec3::new(9.40, 4.10, 9.80),
            target: Vec3::new(-2.20, 5.20, -4.80),
            fov_deg: 52.0,
        },
        // 5. Technocrane dawn reveal framing both 145 m Hyperboloid Cooling Towers & river intake
        RailKeyframe {
            eye: Vec3::new(-6.80, 6.80, 15.20),
            target: Vec3::new(0.40, 5.20, -5.20),
            fov_deg: 50.0,
        },
    ];

    static ALPINE_RAIL: [RailKeyframe; 4] = [
        RailKeyframe {
            eye: Vec3::new(-9.20, 2.20, 9.40),
            target: Vec3::new(1.20, 4.20, -4.20),
            fov_deg: 56.0,
        },
        RailKeyframe {
            eye: Vec3::new(-5.80, 3.10, 6.20),
            target: Vec3::new(1.80, 4.80, -6.20),
            fov_deg: 58.0,
        },
        RailKeyframe {
            eye: Vec3::new(-1.80, 4.20, 4.80),
            target: Vec3::new(2.20, 5.40, -7.20),
            fov_deg: 56.0,
        },
        RailKeyframe {
            eye: Vec3::new(-6.40, 5.80, 10.40),
            target: Vec3::new(1.40, 5.60, -7.80),
            fov_deg: 54.0,
        },
    ];

    static CHARACTER_CAST_RAIL: [RailKeyframe; 5] = [
        // 1. Intimate portrait close-up on Mei (`1.64 m`, sage wool-tweed & 1K skin micro-pores)
        RailKeyframe {
            eye: Vec3::new(-2.10, 1.48, 1.85),
            target: Vec3::new(-1.72, 1.38, 0.06),
            fov_deg: 36.0,
        },
        // 2. Smooth lateral dolly past Vivid (`1.84 m`, 10-FACS crimson tweed muse, corneal eye catchlights!)
        RailKeyframe {
            eye: Vec3::new(-0.62, 1.56, 1.72),
            target: Vec3::new(-0.60, 1.48, -0.06),
            fov_deg: 35.0,
        },
        // 3. Continuing smoothly across Lucas (charcoal herringbone trench) & Daniel (alpine ochre parka)
        RailKeyframe {
            eye: Vec3::new(1.18, 1.54, 1.88),
            target: Vec3::new(1.22, 1.46, 0.02),
            fov_deg: 38.0,
        },
        // 4. Low 3/4 boot-grounding & wet flagstone reflection sweep showing exact 0.000 m contact
        RailKeyframe {
            eye: Vec3::new(2.45, 0.96, 3.05),
            target: Vec3::new(-0.25, 1.05, -0.05),
            fov_deg: 44.0,
        },
        // 5. Full 4-archetype theatrical ensemble reveal against weathered 2K Haussmann limestone
        RailKeyframe {
            eye: Vec3::new(0.0, 1.46, 4.35),
            target: Vec3::new(0.0, 1.15, -0.05),
            fov_deg: 42.0,
        },
    ];

    match preset {
        ProcInteriorPreset::RueDeSeineBlock | ProcInteriorPreset::KonbiniInterior => &PARIS_RAIL,
        ProcInteriorPreset::NuclearTwin => &NUCLEAR_RAIL,
        ProcInteriorPreset::CharacterCast => &CHARACTER_CAST_RAIL,
        _ => &ALPINE_RAIL,
    }
}

/// Report 48 static oblique human eye-level `3/4` CinemaScope hero pose for `--cinema-scope` photos.
pub fn cinema_scope_hero_pose(preset: ProcInteriorPreset) -> Option<(Vec3, Vec3, f32)> {
    match preset {
        ProcInteriorPreset::RueDeSeineBlock => Some((
            // Oblique 33mm Parisian boulevard frame cleanly on the wet cobblestone roadway:
            // foreground bollards + glossy 2K cobblestone puddles + BOTH backlit Truffaut & Varda
            // posters + 34 Edison marquee + Konbini doorway + receding Haussmann bays!
            Vec3::new(-11.20, 1.85, 8.25),
            Vec3::new(2.20, 2.75, -0.80),
            50.0,
        )),
        ProcInteriorPreset::NuclearTwin => Some((
            // Oblique low catwalk frame looking cleanly OVER safety-yellow rails & 3 red gate valves
            // with bolted stainless main-steam pipes framing the left wing, wet 2K dawn concrete apron,
            // full-body NRC safety engineers, 2K weathered steel hall, and twin 2K concrete domes & towers!
            Vec3::new(-9.20, 2.85, 11.40),
            Vec3::new(0.80, 3.65, -4.80),
            54.0,
        )),
        ProcInteriorPreset::CharacterCast => Some((
            // Crisp theatrical 42 deg full-ensemble framing of all 4 HM08 character archetypes
            Vec3::new(0.0, 1.46, 4.25),
            Vec3::new(0.0, 1.14, -0.05),
            42.0,
        )),
        _ => None,
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct CinemaScopePlugin;

impl Plugin for CinemaScopePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CinemaScopeState>()
            .add_systems(Startup, setup_cinema_scope_overlay)
            .add_systems(Update, handle_cinema_scope_keys.in_set(SimSet::Hud))
            .add_systems(
                PostUpdate,
                (
                    sync_cinema_scope_overlay,
                    apply_cinema_scope_grade_and_rail,
                )
                    .chain(),
            );
    }
}

fn setup_cinema_scope_overlay(
    mut commands: Commands,
    launch: Option<Res<CinemaScopeLaunch>>,
    mut state: ResMut<CinemaScopeState>,
) {
    if let Some(cfg) = launch {
        state.enabled = cfg.enabled || cfg.rail_duration_s.is_some();
        if let Some(dur) = cfg.rail_duration_s {
            state.rail_active = true;
            state.rail_duration_s = dur.clamp(3.0, 60.0);
        }
        state.dirty = true;
    }
    let vis = if state.enabled {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };

    // Exact 2.39:1 CinemaScope obsidian theatrical mattes (`16.5%` top + `16.5%` bottom in 16:10 -> `1440×603` aperture!)
    for is_top in [true, false] {
        commands.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: if is_top { Val::Px(0.0) } else { Val::Auto },
                bottom: if is_top { Val::Auto } else { Val::Px(0.0) },
                height: Val::Percent(16.5),
                ..default()
            },
            BackgroundColor(Color::srgb(0.015, 0.018, 0.024)),
            GlobalZIndex(90),
            CinemaLetterboxBar,
            vis,
        ));
    }
}

fn handle_cinema_scope_keys(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut state: ResMut<CinemaScopeState>,
) {
    let Some(keys) = keys else {
        return;
    };
    if keys.just_pressed(KeyCode::F4) {
        state.enabled = !state.enabled;
        state.dirty = true;
    }
}

fn sync_cinema_scope_overlay(
    mut state: ResMut<CinemaScopeState>,
    mut bars: Query<&mut Visibility, With<CinemaLetterboxBar>>,
) {
    if !state.dirty {
        return;
    }
    state.dirty = false;
    let vis = if state.enabled {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut v in &mut bars {
        *v = vis;
    }
}

fn apply_cinema_scope_grade_and_rail(
    time: Res<Time>,
    mut state: ResMut<CinemaScopeState>,
    expedition: Option<Res<Expedition>>,
    mut cameras: Query<
        (
            &mut Transform,
            &mut Projection,
            Option<&mut Exposure>,
            Option<&mut Bloom>,
            Option<&mut ColorGrading>,
        ),
        With<Camera3d>,
    >,
) {
    if !state.enabled && !state.rail_active {
        return;
    }

    if state.rail_active {
        state.rail_elapsed_s += time.delta_secs();
    }

    let Some(exp) = expedition.as_deref() else {
        return;
    };
    let Some(cfg) = exp.proc_interior else {
        return;
    };
    let y_lift = match cfg.preset {
        ProcInteriorPreset::RueDeSeineBlock
        | ProcInteriorPreset::KonbiniInterior
        | ProcInteriorPreset::CharacterCast => 0.38,
        ProcInteriorPreset::AlpinePilgrim
        | ProcInteriorPreset::GlacialLake
        | ProcInteriorPreset::NuclearTwin => 0.58,
        _ => 0.0,
    };
    let base = Vec3::new(
        cfg.anchor.x as f32 - ground(exp.render_origin).x,
        cfg.base_y + y_lift,
        cfg.anchor.y as f32 - ground(exp.render_origin).z,
    );

    for (mut tf, mut proj, exposure, bloom, grading) in &mut cameras {
        // 1. Report 48/49 Optical Halation (`FOG_GLOW` equivalent) + Punchy AgX Filmic Grade
        //    + Nocturnal Exposure Discipline (floors EV100 >= 10.65 so 2400K Edison marquee bulbs,
        //    streetlamps & lit Konbini aisles glow with deep chiaroscuro and ZERO whiteout!)
        if state.enabled {
            if let Some(mut exp) = exposure
                && exp.ev100 < 10.65
            {
                exp.ev100 = 10.65;
            }
            if let Some(mut b) = bloom {
                b.intensity = 0.16;
                b.low_frequency_boost = 0.65;
                b.low_frequency_boost_curvature = 0.88;
                b.high_pass_frequency = 0.94;
            }
            if let Some(mut g) = grading {
                g.global.post_saturation = 1.11;
                g.midtones.contrast = 1.18;
                g.shadows.contrast = 1.10;
                g.shadows.gain = 0.94;
                g.highlights.gain = 1.04;
            }
        }

        // 2. Continuous Unbroken Catmull-Rom `Plan-Séquence` Camera Rail (OR static oblique CinemaScope hero pose!)
        if state.rail_active && exp.is_archviz() {
            let keys = cinema_rail_keyframes(cfg.preset);
            let eyes: Vec<Vec3> = keys.iter().map(|k| k.eye).collect();
            let targets: Vec<Vec3> = keys.iter().map(|k| k.target).collect();
            let raw_u = (state.rail_elapsed_s / state.rail_duration_s.max(1.0)).clamp(0.0, 1.0);
            // Smooth ease-in-out S-curve for Steadicam acceleration/deceleration
            let u = raw_u * raw_u * (3.0 - 2.0 * raw_u);
            let eye_w = base + eval_catmull_rom_vec3(&eyes, u);
            let tgt_w = base + eval_catmull_rom_vec3(&targets, u);
            *tf = Transform::from_translation(eye_w).looking_at(tgt_w, Vec3::Y);

            let fov_idx = (u * (keys.len() - 1) as f32).clamp(0.0, (keys.len() - 1) as f32);
            let i0 = (fov_idx.floor() as usize).min(keys.len() - 1);
            let i1 = (i0 + 1).min(keys.len() - 1);
            let frac = fov_idx - i0 as f32;
            let fov_deg = keys[i0].fov_deg + (keys[i1].fov_deg - keys[i0].fov_deg) * frac;
            if let Projection::Perspective(ref mut p) = *proj {
                p.fov = fov_deg.to_radians();
            }
        } else if state.enabled
            && exp.is_archviz()
            && exp.archviz_yaw_deg.is_none()
            && let Some((eye_l, tgt_l, fov_deg)) = cinema_scope_hero_pose(cfg.preset)
        {
            let orbit_rad = if exp.camera_orbit_deg.abs() > 0.01 {
                let t = (exp.camera_orbit_elapsed / 12.0).clamp(0.0, 1.0);
                let s = t * t * (3.0 - 2.0 * t);
                s * exp.camera_orbit_deg.to_radians()
            } else {
                0.0
            };
            let eye_w = base + eye_l;
            let tgt_w = base + tgt_l;
            let mut pose = Transform::from_translation(eye_w).looking_at(tgt_w, Vec3::Y);
            if orbit_rad.abs() > 1e-4 {
                pose.rotate_y(orbit_rad);
            }
            *tf = pose;
            if let Projection::Perspective(ref mut p) = *proj {
                p.fov = fov_deg.to_radians();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catmull_rom_plan_sequence_rail_is_continuous_and_bounded_across_all_zones() {
        for preset in [
            ProcInteriorPreset::RueDeSeineBlock,
            ProcInteriorPreset::NuclearTwin,
            ProcInteriorPreset::AlpinePilgrim,
            ProcInteriorPreset::CharacterCast,
        ] {
            let keys = cinema_rail_keyframes(preset);
            assert!(keys.len() >= 4);
            let eyes: Vec<Vec3> = keys.iter().map(|k| k.eye).collect();
            let mut prev = eval_catmull_rom_vec3(&eyes, 0.0);
            assert!((prev - keys[0].eye).length() < 1e-4);
            for step in 1..=100 {
                let u = step as f32 / 100.0;
                let cur = eval_catmull_rom_vec3(&eyes, u);
                assert!(cur.is_finite());
                assert!(
                    (cur - prev).length() < 1.2,
                    "Discontinuous jump on {preset:?} rail at u={u:.2}"
                );
                prev = cur;
            }
            assert!((prev - keys[keys.len() - 1].eye).length() < 1e-4);
        }
    }
}
