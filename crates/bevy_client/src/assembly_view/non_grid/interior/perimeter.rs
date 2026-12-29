//! Occupied walls use the same bands, entrance and glazing as the exterior.
use super::*;
use elevations::{Elevation, Mass};
use worldgen::regional::town_interior::envelope::FLOOR_BUILDUP;

pub(super) struct Perimeter<'a> {
    site: entry::Site<'a>,
    section: TownSection,
    sides: Vec<Elevation>,
}

fn audience_window(plan: &TownFloor, pane: FloorRect) -> bool {
    plan.auditorium
        .iter()
        .flat_map(|h| &h.screens)
        .any(|panel| {
            let room = &plan.rooms[panel.room];
            room.bounds.intersects(pane)
                && plates(room.bounds, room.cutouts())
                    .into_iter()
                    .any(|p| p.intersects(pane))
        })
}

impl<'a> Perimeter<'a> {
    pub fn survey(
        b: &'a NonGridBuilding,
        section: TownSection,
        origin: Point,
        neighbours: &'a TownEnvelope,
    ) -> Self {
        let mass = Mass::survey(b, section, [f64::from(origin.x), f64::from(origin.y)]);
        let site = entry::Site {
            origin,
            building: b,
            neighbours,
            portal: mass.portal,
            base_y: section.slab(0),
        };
        Self {
            site,
            section,
            sides: mass.elevations().collect(),
        }
    }

    pub fn emit(
        &self,
        batch: &mut Batch,
        frame: Frame,
        finish: &Finish,
        level: i8,
        plan: &TownFloor,
    ) {
        for &face in &self.sides {
            if (face.start..face.end).contains(&(level as u8)) {
                self.wall(batch, frame, finish, level, plan, face);
            }
        }
    }

    /// A run of solid wall must cover the back of the unit. The plan
    /// normally allows 18 mm for trim. A freestanding island has no mount.
    pub(super) fn supports(
        &self,
        floor: &TownFloor,
        level: i8,
        fitting: worldgen::regional::town_interior::FixturePlacement,
    ) -> bool {
        let bounds = fitting.bounds;
        let t = usize::from(fitting.quarter_turns & 1);
        let n = 1 - t;
        let covers = |r: FloorRect| {
            let gap = if fitting.quarter_turns < 2 {
                bounds.min[n] - r.max[n]
            } else {
                r.min[n] - bounds.max[n]
            };
            (0..=24).contains(&gap) && r.min[t] <= bounds.min[t] && r.max[t] >= bounds.max[t]
        };
        if floor.partitions.iter().copied().any(covers) {
            return true;
        }
        self.sides.iter().copied().any(|face| {
            face.wall.axis() == n
                && (face.start..face.end).contains(&(level as u8))
                && covers(face.wall.bounds)
                && !self
                    .openings(face, level, self.section.rise - SLAB, true)
                    .iter()
                    .any(|&(lo, hi, _, _)| {
                        lo < bounds.max[t] as f32 * MM && hi > bounds.min[t] as f32 * MM
                    })
        })
    }

    fn openings(
        &self,
        face: Elevation,
        level: i8,
        wall_h: f32,
        archviz: bool,
    ) -> Vec<(f32, f32, f32, f32)> {
        let t = 1 - face.wall.axis();
        let a0 = face.wall.bounds.min[t] as f32 * MM;
        let a1 = face.wall.bounds.max[t] as f32 * MM;
        // Collect ordered openings `(lo, hi, sill_h, head_h)` along `[a0, a1]`.
        let mut openings: Vec<(f32, f32, f32, f32)> = Vec::new();
        let span_on_run = |left: f32, right: f32| {
            let [a, b] = [left, right].map(|x| face.local(x));
            (a.min(b).max(a0), a.max(b).min(a1))
        };
        if level == 0
            && let Some([a, b]) = face.opening
        {
            let (lo, hi) = span_on_run(a, b);
            if lo < hi {
                openings.push((lo, hi, 0., (2.24 - FLOOR_BUILDUP).min(wall_h)));
            }
        }
        if archviz && wall_h >= 2.10 {
            let b = self.site.building;
            let slab = self.section.slab(level);
            let exposure = self.site.exposure(face.mid, face.rot, slab);
            let grammar = facade_grammar_for(b.identity.genre);
            for window in face.windows(level as u8, b.use_kind, grammar, self.section.rise) {
                if window.fits(&exposure, slab) {
                    let (lo, hi) =
                        span_on_run(window.x - window.width * 0.5, window.x + window.width * 0.5);
                    openings.push((
                        lo,
                        hi,
                        window.bottom - FLOOR_BUILDUP,
                        window.head - FLOOR_BUILDUP,
                    ));
                }
            }
        }
        openings.sort_by(|a, b| a.0.total_cmp(&b.0));
        openings
    }

    fn wall(
        &self,
        batch: &mut Batch,
        frame: Frame,
        finish: &Finish,
        level: i8,
        plan: &TownFloor,
        face: Elevation,
    ) {
        let run = face.wall;
        let n = run.axis();
        let t = 1 - n;
        let along_x = n == 1;
        let inward_sign = if run.side.is_multiple_of(2) { -1. } else { 1. };
        let wall_t = run.bounds.size()[n] as f32 * MM;
        let perp_coord = run.face() as f32 * MM + inward_sign * wall_t * 0.5;
        let a0 = run.bounds.min[t] as f32 * MM;
        let a1 = run.bounds.max[t] as f32 * MM;
        let (wall_surf, wall_tint) = finish.wall;
        let archviz = finish.archviz;
        let center = frame.origin.with_y(0.);
        let base_y = frame.origin.y;
        let rot = frame.rot;
        let camera = Vec3::new(36., 0., 40.).normalize();
        let wall_h = if archviz {
            finish.height
        } else if (face.rot * Vec3::Z).dot(camera) < 0.12 {
            NON_GRID_ISO_BACK_WALL_H
        } else {
            NON_GRID_ISO_CUTAWAY_WALL_H
        };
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

        let openings = self.openings(face, level, wall_h, archviz);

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

                // A continuous lining blocks the sun. Folded velvet and a
                // rail sit between the mullion and the inside of the reveal.
                // The hall can share this wall with a lobby or service room.
                let mut pane = FloorRect {
                    min: [0; 2],
                    max: [0; 2],
                };
                pane.min[n] = run.face() + inward_sign as i32 * (run.bounds.size()[n] + 96);
                pane.max[n] = pane.min[n] + 1;
                pane.min[t] = (olo / MM).round() as i32;
                pane.max[t] = (ohi / MM).round() as i32;
                if audience_window(plan, pane) {
                    let low = base_y + sill_h + 0.045;
                    let high = base_y + head_h - 0.035;
                    let depth = inward_sign * wall_t;
                    let cloth = Surface::CinemaCloth;
                    emit_box(
                        batch,
                        olo + 0.05,
                        ohi - 0.05,
                        low,
                        high,
                        depth * 0.20,
                        0.022,
                        color([0.30, 0.082, 0.115], 1.),
                        cloth,
                    );
                    let folds = (((ohi - olo - 0.11) / 0.14).round() as i32).max(1);
                    let step = (ohi - olo - 0.11) / folds as f32;
                    for fold in 0..folds {
                        let x = olo + 0.055 + fold as f32 * step;
                        emit_box(
                            batch,
                            x + 0.21 * step,
                            x + 0.79 * step,
                            low,
                            high,
                            depth * 0.32,
                            0.028,
                            color([0.47, 0.145, 0.16], 1.),
                            cloth,
                        );
                    }
                    emit_box(
                        batch,
                        olo + 0.05,
                        ohi - 0.05,
                        high - 0.076,
                        high,
                        depth * 0.43,
                        0.024,
                        color([0.60, 0.42, 0.24], 1.),
                        Surface::Sheet,
                    );
                }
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
                // A wrapped opening ends at the corner. A post here would
                // stand inside the approach-to-entry sweep.
                for (lo, hi, show) in [
                    (olo, olo + 0.075, olo > a0 + 0.001),
                    (ohi - 0.075, ohi, ohi < a1 - 0.001),
                ] {
                    if show {
                        emit_box(
                            batch,
                            lo,
                            hi,
                            base_y,
                            base_y + head_h,
                            0.,
                            wall_t + 0.025,
                            door_jamb,
                            Surface::DoorTimber,
                        );
                    }
                }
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
}
