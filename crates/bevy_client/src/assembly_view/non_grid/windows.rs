//! A common schedule of openings for the outside, cutaway and skyline.
//! Dimensions are relative to the wall midpoint and the structural slab.
//! Only the finish, trim and glazing mesh change with distance.
use super::*;
use elevations::Elevation;

#[derive(Clone, Copy, Debug)]
pub(super) struct Window {
    pub column: usize,
    pub x: f32,
    pub width: f32,
    pub bottom: f32,
    pub head: f32,
    pub limit: f32,
    pub shop: bool,
}

impl Window {
    pub(super) fn fits(self, exposure: &entry::Exposure<'_>, slab: f32) -> bool {
        if self.shop {
            exposure.clear(self.x, self.limit * 0.5, 0.39, slab)
        } else {
            exposure.clear(self.x, self.width * 0.5 + 0.24, 0.48, slab + 0.34)
        }
    }
}

impl Elevation {
    /// Map a horizontal façade coordinate back to the unrotated survey.
    pub(super) fn local(self, x: f32) -> f32 {
        self.along + x * elevations::tangent_sign(self.side)
    }

    pub(super) fn cases(self, rise: f32) -> impl Iterator<Item = Window> {
        self.displays().flat_map(move |[lo, hi]| {
            let run = hi - lo;
            let count = (run / 2.30).ceil().max(1.) as usize;
            let pitch = run / count as f32;
            (0..count).map(move |col| Window {
                column: col,
                x: lo + (col as f32 + 0.5) * pitch,
                width: pitch - 0.20,
                bottom: 0.48,
                head: 2.48f32.min(rise - 0.40),
                limit: pitch,
                shop: true,
            })
        })
    }

    pub(super) fn windows(
        self,
        level: u8,
        usage: ParcelUse,
        grammar: FacadeGrammar,
        rise: f32,
    ) -> impl Iterator<Item = Window> {
        let span = self.span;
        let enabled = !self.party && span >= 1.85 && (self.start..self.end).contains(&level);
        let display = level == 0 && self.glazed_base(usage);
        let pitch = match grammar {
            FacadeGrammar::Industrial => 2.40,
            _ if usage == ParcelUse::Commercial => 2.25,
            _ => 2.45,
        };
        let cols = if enabled && !display {
            ((span - 1.4) / pitch).floor().max(1.) as usize
        } else {
            0
        };
        let cases = (enabled && display)
            .then(|| self.cases(rise))
            .into_iter()
            .flatten();
        cases.chain((0..cols).filter_map(move |column| {
            let modern = (span - 0.76).max(1.1) / cols as f32;
            let x = if grammar == FacadeGrammar::Modernist {
                (column as f32 + 0.5 - cols as f32 * 0.5) * modern
            } else if cols == 1 {
                0.
            } else {
                (column as f32 / (cols - 1) as f32 - 0.5) * (span - 2.)
            };
            let mut limit = (span - 2. * x.abs() - 0.48).max(0.);
            if grammar == FacadeGrammar::Modernist {
                // Keep both jambs clear of the adjacent opening.
                limit = limit.min(modern - 0.24);
            }
            let (width, height) = match grammar {
                FacadeGrammar::Modernist => (
                    (modern - 0.14).clamp(1.30, 2.45),
                    (rise * 0.48).clamp(1.24, 1.54),
                ),
                FacadeGrammar::Industrial => (1.52f32.min(span - 0.9), 1.72),
                FacadeGrammar::ArtDeco => (1.36, (rise * 0.58).clamp(1.48, 1.82)),
                FacadeGrammar::TimberCraft => (1.32, 1.44),
                FacadeGrammar::HistoricClassical => match usage {
                    ParcelUse::Civic => (1.55, 1.88),
                    ParcelUse::Commercial => (1.44, 1.66),
                    _ => (1.36, 1.56),
                },
            };
            let width = width.min(limit);
            if width < 0.65 || level == 0 && self.crosses_door(x, width * 0.5 + 0.40) {
                return None;
            }
            Some(Window {
                column,
                x,
                width,
                limit,
                bottom: rise * 0.53 - height * 0.5,
                head: rise * 0.53 + height * 0.5,
                shop: false,
            })
        }))
    }
}
