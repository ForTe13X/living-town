//! Dress a surveyed wall in the local architectural language. No window,
//! balcony or transom is placed across the internal seam of a return.
use super::*;
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    batch: &mut Batch,
    elevation: elevations::Elevation,
    base_y: f32,
    storey_h: f32,
    use_kind: ParcelUse,
    genre: ArchitecturalGenre,
    trim: Tint,
    accent: Tint,
    style_hash: u64,
    site: Option<entry::Site<'_>>,
) {
    let elevations::Elevation {
        mid: center,
        rot: frot,
        span,
        side,
        front: is_front,
        start,
        end,
        ..
    } = elevation;
    let storeys = u32::from(end - start);
    let street = start == 0;
    let face = site
        .map(|s| s.exposure(center, frot, base_y))
        .unwrap_or_default();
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
    let place = |batch: &mut Batch, lx: f32, ly: f32, lz: f32, size: Vec3, tint: Tint| {
        batch.surface_oriented_box(
            center + frot * Vec3::new(lx, base_y + ly, lz),
            size,
            frot,
            tint,
            Surface::ResidentialLimestone,
        );
    };
    let place_pbr =
        |batch: &mut Batch, lx: f32, ly: f32, lz: f32, size: Vec3, tint: Tint, surf: Surface| {
            draw_box_projected(
                batch,
                center + frot * Vec3::new(lx, base_y + ly, lz),
                frot,
                size,
                tint,
                surf,
            );
        };
    // Genre-authentic facade articulation: bold `0.25–0.35 m` projecting stone cornices,
    // belt courses, and corner pilasters paired with `FacadeWeatheringMaterial` exterior walls.
    let full_h = storeys as f32 * storey_h;
    if face.clear(0., span * 0.5 + 0.16, 0.48, base_y) {
        match grammar {
            FacadeGrammar::HistoricClassical => {
                for sx in [-span * 0.5 + 0.20, span * 0.5 - 0.20] {
                    if elevation.crosses_door(sx, 0.29) {
                        continue;
                    }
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
                    if elevation.crosses_door(sx, 0.29) {
                        continue;
                    }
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
                    if elevation.crosses_door(sx, 0.29) {
                        continue;
                    }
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
        for [lo, hi] in elevation.ground_runs(0.) {
            place(
                batch,
                (lo + hi) * 0.5,
                0.34,
                0.05,
                Vec3::new(hi - lo, 0.68, 0.12),
                frame_dark,
            );
        }
    }
    for st in 0..storeys {
        let fy = st as f32 * storey_h;
        if st == 0 && elevation.glazed_base(use_kind) {
            shopfront::Finish {
                frame: frame_dark,
                mullion,
                sill,
                cloth: accent,
            }
            .draw(batch, elevation, &face, base_y, storey_h, use_kind);
            continue;
        }
        let level = start + st as u8;
        for window in elevation.windows(level, use_kind, grammar, storey_h) {
            if !window.fits(&face, base_y + fy) {
                continue;
            }
            let (lx, ww, max_ww, c) = (window.x, window.width, window.limit, window.column);
            let wh = window.head - window.bottom;
            let wy = fy + window.bottom + 0.5 * wh;
            let ghw = ww * 0.5;
            let ghh = wh * 0.5;
            // True `0.20 m` recessed window reveal embrasure (`FACADE_WINDOW_REVEAL_DEPTH_M`):
            // glazing sits deep at `lz = +0.020 m` inside `0.220 m` projecting dressed stone/masonry
            // jamb reveals, dark-shadowed inner cheeks, deep top soffit overhang, sloped projecting
            // stone sill (`+5.5 cm` past jambs with dark under-sill shadow drip), and recessed sash.
            let reveal_depth = reveal_outer;
            let jamb_w = 0.12_f32.min(((max_ww - ww) * 0.5).max(0.08));
            let jamb_surf = match grammar {
                FacadeGrammar::Industrial | FacadeGrammar::ArtDeco => Surface::TowerDressedStone,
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
                .wrapping_add(c * 7))
                % win_palette.len();
            let pane_top = win_palette[wi];
            let pane_bot = mul_tint(pane_top, 0.72);
            let gp = |x: f32, y: f32| {
                center + frot * Vec3::new(lx + x, base_y + wy + y, FACADE_WINDOW_GLASS_OFFSET_M)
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
            let place_sloped_sill = |batch: &mut Batch,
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
                    center + frot * Vec3::new(lx, base_y + sy + sill_h * 0.44, sill_total_d * 0.53),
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
                    place_sloped_sill(batch, rib_w, 0.11, mul_tint(sill, 0.92), Surface::Concrete);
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
                    place_sloped_sill(batch, ww + 0.30, 0.13, sill, Surface::ResidentialLimestone);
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
                    if genre == ArchitecturalGenre::MachiyaTimber && street && st == 0 {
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
                    place_sloped_sill(batch, ww + 0.32, 0.12, sill, Surface::ResidentialLimestone);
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
                    place_sloped_sill(batch, ww + 0.36, 0.14, sill, Surface::ResidentialLimestone);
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
                && (c + st as usize).is_multiple_of(2)
                && (is_front || side == 0 || side == 2);
            if balcony
                && lx.abs() + ww * 0.5 + 0.24 <= span * 0.5 + 0.001
                && face.clear(lx, ww * 0.5 + 0.28, 0.69, base_y + fy + 0.12)
            {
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
