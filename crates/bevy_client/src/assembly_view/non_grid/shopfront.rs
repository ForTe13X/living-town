//! Project each shop window separately. A continuous kickplate, glazing or
//! grille would seal the entrance at an off-centre or wraparound portal.
use super::*;
use elevations::Elevation;

pub(super) struct Finish {
    pub frame: Tint,
    pub mullion: Tint,
    pub sill: Tint,
    pub cloth: Tint,
}

impl Finish {
    pub fn draw(
        &self,
        batch: &mut Batch,
        face: Elevation,
        exposure: &entry::Exposure<'_>,
        bottom: f32,
        rise: f32,
        usage: ParcelUse,
    ) {
        for window in face.cases(rise) {
            if !window.fits(exposure, bottom) {
                continue;
            }
            let at = face.mid + face.rot * Vec3::new(window.x, bottom, 0.);
            self.case(batch, at, face.rot, window, rise, face.front);
        }
        for [lo, hi] in face.displays() {
            let center = (lo + hi) * 0.5;
            let width = hi - lo;
            if usage == ParcelUse::Commercial
                && face.front
                && rise >= 2.9
                && exposure.clear(center, width * 0.5, 1.28, bottom + 2.24)
            {
                let at = face.mid + face.rot * Vec3::new(center, bottom, 0.);
                self.canopy(batch, at, face.rot, width, rise);
            }
        }
    }

    fn case(
        &self,
        batch: &mut Batch,
        at: Vec3,
        rot: Quat,
        window: windows::Window,
        rise: f32,
        front: bool,
    ) {
        let width = window.limit;
        let bar = |batch: &mut Batch, x, y, z, w, h, d, tint, surface| {
            draw_box_projected(
                batch,
                at + rot * Vec3::new(x, y, z),
                rot,
                Vec3::new(w, h, d),
                tint,
                surface,
            );
        };
        let glass = |batch: &mut Batch, y0, y1, tint| {
            let edge = width * 0.5 - 0.094;
            let corner = |x, y| at + rot * Vec3::new(x, y, FACADE_WINDOW_GLASS_OFFSET_M);
            let shade = mul_tint(tint, 0.72);
            batch.projected_surface_face_colors(
                [
                    corner(-edge, y0),
                    corner(edge, y0),
                    corner(edge, y1),
                    corner(-edge, y1),
                ],
                [shade, shade, tint, tint],
                Surface::FacadeGlass,
                SurfaceProjection {
                    origin: corner(-edge, y1),
                    u: rot * Vec3::X,
                    v: Vec3::NEG_Y,
                },
            );
        };
        let head = window.head;
        let rail = head - 0.49;
        let glass_tint = color([0.08, 0.12, 0.18], 1.);
        glass(batch, 0.48, rail, glass_tint);
        glass(
            batch,
            rail,
            head,
            if front {
                color([0.42, 0.31, 0.18], 1.)
            } else {
                glass_tint
            },
        );
        let stone = Surface::TowerDressedStone;
        let metal = Surface::Sheet;
        bar(
            batch,
            0.,
            0.21,
            0.11,
            width,
            0.42,
            0.22,
            color([0.48, 0.49, 0.50], 1.),
            stone,
        );
        bar(batch, 0., 0.451, 0.15, width, 0.066, 0.30, self.sill, stone);
        bar(
            batch,
            0.,
            0.396,
            0.138,
            width,
            0.028,
            0.044,
            mul_tint(self.frame, 0.42),
            metal,
        );
        for side in [-1., 1.] {
            let axis = side * (width * 0.5 - 0.05);
            bar(
                batch,
                axis,
                (0.48 + head) * 0.5,
                0.10,
                0.10,
                head - 0.48,
                0.20,
                self.mullion,
                metal,
            );
        }
        bar(
            batch,
            0.,
            rail,
            0.085,
            width - 0.20,
            0.086,
            0.17,
            self.frame,
            metal,
        );
        bar(
            batch,
            0.,
            head - 0.025,
            0.075,
            width - 0.20,
            0.05,
            0.15,
            mul_tint(self.frame, 0.46),
            metal,
        );
        let fascia = (rise - head - 0.05).clamp(0.18, 0.40);
        bar(
            batch,
            0.,
            head + fascia * 0.5,
            0.14,
            width,
            fascia,
            0.28,
            self.frame,
            metal,
        );
        bar(
            batch,
            0.,
            head + fascia * 0.5,
            0.30,
            width - 0.07,
            fascia * 0.65,
            0.05,
            self.cloth,
            metal,
        );
    }

    fn canopy(&self, batch: &mut Batch, at: Vec3, rot: Quat, width: f32, rise: f32) {
        let count = (width / 0.46).round().clamp(3., 24.) as usize;
        let pitch = width / count as f32;
        let tilt = 0.30_f32;
        let slope = rot * Quat::from_rotation_x(tilt);
        let reach = 1.14;
        let z = 0.07 + reach * tilt.cos();
        let y = (rise - 0.14).min(2.84);
        let edge = y - reach * tilt.sin();
        for stripe in 0..count {
            let x = (stripe as f32 + 0.5) * pitch - width * 0.5;
            let shade = if stripe.is_multiple_of(2) {
                self.cloth
            } else {
                color([0.83, 0.80, 0.73], 1.)
            };
            batch.surface_oriented_box(
                at + rot * Vec3::new(x, (edge + y) * 0.5, (z + 0.07) * 0.5),
                Vec3::new(pitch, 0.055, reach),
                slope,
                shade,
                Surface::ResidentialLimestone,
            );
            batch.surface_oriented_box(
                at + rot * Vec3::new(x, edge - 0.07, z),
                Vec3::new(pitch, 0.16, 0.037),
                rot,
                shade,
                Surface::ResidentialLimestone,
            );
        }
    }
}
