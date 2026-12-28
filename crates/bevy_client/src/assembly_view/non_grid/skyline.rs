//! Both skyline rings use the same vertical sections and wall runs as
//! the walkable buildings. Density of detail changes with distance.
use super::elevations::{Elevation, Mass, Slab};
use super::*;

#[derive(Clone, Copy)]
struct Finish {
    wall_tint: Tint,
    roof_tint: Tint,
    trim_tint: Tint,
    roof_grammar: RoofGrammar,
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
impl Finish {
    fn new(b: &NonGridBuilding) -> Self {
        let st = genre_style(b);
        Self {
            wall_tint: scale_tint_rgb(st.wall_rgb, surface_mean_albedo_scale(st.wall_surface)),
            roof_tint: scale_tint_rgb(st.roof_rgb, surface_mean_albedo_scale(st.roof_surface)),
            trim_tint: scale_tint_rgb(st.trim_rgb, 0.76),
            roof_grammar: roofscape::school(b).roof_grammar(),
        }
    }
}

pub(in crate::assembly_view) fn draw(
    batch: &mut Batch,
    b: &NonGridBuilding,
    mass: Mass,
    windows: bool,
) {
    let spec = Finish::new(b);
    let bottom = mass.section.low - 0.56;
    let rot = mass.street;
    let w_bot = mul_tint(spec.wall_tint, 0.72);
    let w_top = mul_tint(spec.wall_tint, 0.98);
    for panel in mass.elevations() {
        let y0 = if panel.start == 0 {
            bottom
        } else {
            mass.section.slab(panel.start as i8)
        };
        let y1 = mass.section.slab(panel.end as i8);
        let p = panel.mid + Vec3::Y * y0;
        let u = panel.rot * Vec3::X * (panel.span * 0.5);
        let d = Vec3::Y * (y1 - y0);
        batch.face_colors(
            [p - u, p + u, p + u + d, p - u + d],
            [w_bot, w_bot, w_top, w_top],
        );
        if windows && !panel.party && panel.span >= 1.85 {
            bays(batch, b, mass, spec, panel);
        }
    }
    let mut cap = |slab: Slab, y: f32| {
        batch.oriented_box(
            slab.center + Vec3::Y * (y + 0.085),
            Vec3::new(slab.hw * 2. + 0.08, 0.17, slab.hd * 2. + 0.08),
            rot,
            spec.roof_tint,
        );
    };
    let base = mass.structure.bands()[0];
    for r in base.plate.wings.into_iter().flatten() {
        cap(mass.slab(r), mass.section.slab(base.end as i8));
    }
    for band in mass.structure.bands() {
        if mass.structure.tower || band.end == mass.section.levels {
            cap(
                mass.slab(band.plate.main),
                mass.section.slab(band.end as i8),
            );
        }
    }
    let upper = mass.upper();
    let Slab { center, hw, hd } = upper;
    let h = mass.section.eaves();
    if (mass.structure.tower || roofscape::flat(b))
        && let Some(e) = roofscape::RoofPlant::fit(upper, b.style_hash)
    {
        batch.oriented_box(
            center + rot * Vec3::new(e.x, h + 1.30, e.z),
            Vec3::new(2. * e.half[0], 2.6, 2. * e.half[1]),
            rot,
            spec.trim_tint,
        );
    }
    if mass.structure.tower {
        return;
    }
    let pt = |x, y, z| center + rot * Vec3::new(x, y, z);
    let min_half = hw.min(hd);
    let ch = match spec.roof_grammar {
        RoofGrammar::Gable | RoofGrammar::StandingSeamGable
            if b.typology == NonGridTypology::DetachedLCottage =>
        {
            (hd * 0.56).clamp(1.3, 2.5)
        }
        RoofGrammar::Gable | RoofGrammar::StandingSeamGable => (min_half * 0.48).clamp(1.4, 2.85),
        RoofGrammar::LowHip | RoofGrammar::MachiyaEave => (min_half * 0.38).clamp(1.05, 1.85),
        RoofGrammar::Mansard => 1.85,
        _ => return,
    };
    match spec.roof_grammar {
        RoofGrammar::Gable | RoofGrammar::StandingSeamGable => {
            let (rrot, rw, rd) = if hw >= hd || b.typology == NonGridTypology::DetachedLCottage {
                (rot, hw + 0.22, hd + 0.24)
            } else {
                (
                    rot * Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                    hd + 0.22,
                    hw + 0.24,
                )
            };
            let rpt = |x: f32, y: f32, z: f32| center + rrot * Vec3::new(x, y, z);
            let ey = h + 0.16;
            let ry = ey + ch;
            batch.face(
                [
                    rpt(-rw, ey, rd),
                    rpt(rw, ey, rd),
                    rpt(rw, ry, 0.0),
                    rpt(-rw, ry, 0.0),
                ],
                spec.roof_tint,
            );
            batch.face(
                [
                    rpt(rw, ey, -rd),
                    rpt(-rw, ey, -rd),
                    rpt(-rw, ry, 0.0),
                    rpt(rw, ry, 0.0),
                ],
                spec.roof_tint,
            );
            batch.face(
                [
                    rpt(rw, ey, rd),
                    rpt(rw, ey, -rd),
                    rpt(rw, ry, 0.0),
                    rpt(rw, ry, 0.0),
                ],
                w_top,
            );
            batch.face(
                [
                    rpt(-rw, ey, -rd),
                    rpt(-rw, ey, rd),
                    rpt(-rw, ry, 0.0),
                    rpt(-rw, ry, 0.0),
                ],
                w_top,
            );
        }
        RoofGrammar::LowHip | RoofGrammar::MachiyaEave | RoofGrammar::Mansard => {
            let ey = h + 0.16;
            let inset = hw.min(hd)
                * if spec.roof_grammar == RoofGrammar::Mansard {
                    0.30
                } else {
                    0.56
                };
            let rw = (hw - inset).max(0.45);
            let rd = (hd - inset).max(0.45);
            batch.prism(
                [
                    pt(-hw - 0.14, ey, -hd - 0.14),
                    pt(-hw - 0.14, ey, hd + 0.14),
                    pt(hw + 0.14, ey, hd + 0.14),
                    pt(hw + 0.14, ey, -hd - 0.14),
                ],
                [
                    pt(-rw, ey + ch, -rd),
                    pt(-rw, ey + ch, rd),
                    pt(rw, ey + ch, rd),
                    pt(rw, ey + ch, -rd),
                ],
                spec.roof_tint,
            );
        }

        _ => {}
    }
}

fn bays(batch: &mut Batch, b: &NonGridBuilding, mass: Mass, spec: Finish, f: Elevation) {
    let win_tones = [
        color([0.09, 0.14, 0.20], 1.0),
        color([0.14, 0.20, 0.26], 1.0),
        color([0.07, 0.10, 0.14], 1.0),
        color([0.28, 0.23, 0.15], 1.0),
    ];

    let grammar = facade_grammar_for(b.identity.genre);
    let sh = mass.section.rise;
    let fp = |x, y, z| f.mid + f.rot * Vec3::new(x, y, z);
    for st in f.start..f.end {
        let base = mass.section.slab(st as i8);
        if st == 0
            && let Some([lo, hi]) = f.opening
        {
            let h = base + 2.24;
            batch.face(
                [
                    fp(lo, base, 0.055),
                    fp(hi, base, 0.055),
                    fp(hi, h, 0.055),
                    fp(lo, h, 0.055),
                ],
                color([0.22, 0.14, 0.095], 1.),
            );
        }
        if st > 0 && st != f.start {
            // A coloured ribbon replaces the close-up trim geometry.
            let half = f.span * 0.5;
            batch.face(
                [
                    fp(-half, base, 0.05),
                    fp(half, base, 0.05),
                    fp(half, base + 0.13, 0.05),
                    fp(-half, base + 0.13, 0.05),
                ],
                spec.trim_tint,
            );
        }
        for window in f.windows(st, b.use_kind, grammar, sh) {
            let (x, w, c) = (window.x, window.width * 0.5, window.column);
            let d = (window.head - window.bottom) * 0.5;
            let wy = base + window.bottom + d;
            let index = (b.style_hash as usize)
                .wrapping_add(f.side * 11 + usize::from(st) * 19 + c * 5)
                % win_tones.len();
            let top = win_tones[index];
            let bot = mul_tint(top, 0.7);
            batch.face_colors(
                [
                    fp(x - w, wy - d, 0.06),
                    fp(x + w, wy - d, 0.06),
                    fp(x + w, wy + d, 0.06),
                    fp(x - w, wy + d, 0.06),
                ],
                [bot, bot, top, top],
            );
        }
    }
}
