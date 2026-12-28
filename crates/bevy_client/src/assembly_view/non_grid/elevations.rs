//! The same world-space planes drive the detailed frontage and both
//! skyline meshes. Keep offsets in the parcel's local axes until the last
//! transform. At the edge of the region even a sill is below a world f32 ULP.
use super::*;
use worldgen::regional::town_interior::{
    Aperture, FloorRect, TownEntrance, TownStructure, WallRun,
};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub(in crate::assembly_view) struct Mass {
    pub structure: TownStructure,
    pub section: TownSection,
    pub portal: TownEntrance,
    pub center: Vec3,
    pub rot: Quat,
    pub street: Quat,
    front: u8,
    party: u8,
}

/// Coordinates for a façade viewed from outside. Local +Z faces out,
/// +X runs along the face and Y is in the common absolute vertical datum.
#[derive(Clone, Copy)]
pub(in crate::assembly_view) struct Elevation {
    pub wall: WallRun,
    pub along: f32,
    pub mid: Vec3,
    pub rot: Quat,
    pub span: f32,
    pub side: usize,
    pub front: bool,
    pub party: bool,
    pub start: u8,
    pub end: u8,
    /// Interval in face coordinates, clipped to this specific wall run.
    pub opening: Option<[f32; 2]>,
}

impl Elevation {
    pub fn crosses_door(self, center: f32, half: f32) -> bool {
        self.opening
            .is_some_and(|[lo, hi]| center + half > lo && center - half < hi)
    }

    /// Strip the entrance, its casing and corner piers from the display
    /// line. A short return can support a single bay or a plain wall.
    pub fn ground_runs(self, setback: f32) -> impl Iterator<Item = [f32; 2]> {
        let limit = self.span * 0.5 - setback;
        let [a, b] = self.opening.unwrap_or([limit + 1., limit + 1.]);
        [
            [-limit, limit.min(a - 0.18)],
            [(-limit).max(b + 0.18), limit],
        ]
        .into_iter()
        .filter(|[lo, hi]| hi - lo >= 0.1)
    }

    pub fn displays(self) -> impl Iterator<Item = [f32; 2]> {
        self.ground_runs(0.48).filter(|[lo, hi]| hi - lo >= 1.18)
    }

    pub fn glazed_base(self, usage: ParcelUse) -> bool {
        self.start == 0
            && self.span >= 3.2
            && !self.party
            && ((usage == ParcelUse::Commercial && self.front)
                || (self.end >= 3 && (self.front || self.side < 2) && self.span >= 4.2))
    }
}

/// The two negative façade tangents reverse the aperture's local axis.
pub(super) fn tangent_sign(side: usize) -> f32 {
    if matches!(side, 0 | 3) { -1. } else { 1. }
}

pub(super) fn aperture(side: usize, slot: Aperture, mid: f32) -> [f32; 2] {
    let sign = tangent_sign(side);
    let [lo, hi] = if sign < 0. {
        [slot.hi, slot.lo]
    } else {
        [slot.lo, slot.hi]
    };
    [lo, hi].map(|x| sign * (x as f32 * 0.001 - mid))
}

#[derive(Clone, Copy)]
pub(in crate::assembly_view) struct Slab {
    pub center: Vec3,
    pub hw: f32,
    pub hd: f32,
}

#[derive(Clone, Copy)]
struct Run {
    wall: WallRun,
    side: u8,
    face: i32,
    span: Aperture,
    start: u8,
    end: u8,
}

impl Mass {
    pub fn survey(b: &NonGridBuilding, section: TownSection, origin: [f64; 2]) -> Self {
        let [x, z] = [0, 1].map(|i| (b.obb.center[i] - origin[i]) as f32);
        let rot = Quat::from_rotation_y(-b.obb.angle_rad as f32);
        let yaw = [-FRAC_PI_2, FRAC_PI_2, std::f32::consts::PI, 0.][usize::from(b.front_side)];
        Self {
            structure: b.structure(),
            portal: b.entrance(),
            section,
            center: Vec3::new(x, 0., z),
            rot,
            street: rot * Quat::from_rotation_y(yaw),
            front: b.front_side,
            party: b.party_sides,
        }
    }

    /// Front of every street-frame slab is -Z. Centres and dimensions
    /// come from the same four corners as the swept movement tests.
    pub fn slab(self, r: FloorRect) -> Slab {
        let r = self.structure.ground().street_frame(r);
        let [x, z] = [0, 1].map(|i| (r.min[i] + r.max[i]) as f32 * 0.0005);
        let [hw, hd] = r.size().map(|s| s as f32 * 0.0005);
        Slab {
            center: self.center + self.street * Vec3::new(x, 0., z),
            hw,
            hd,
        }
    }

    pub fn upper(self) -> Slab {
        self.slab(self.structure.spine())
    }

    pub fn elevations(self) -> impl Iterator<Item = Elevation> {
        let mut runs = Vec::<Run>::with_capacity(12);
        for band in self.structure.bands() {
            for wall in band.plate.walls() {
                let span = wall.facade_span(band.plate);
                let face = wall.face();
                let side = wall.side;
                if let Some(run) = runs.iter_mut().find(|r| {
                    r.end == band.start && r.side == side && r.face == face && r.span == span
                }) {
                    // A return ending below the eaves does not interrupt the
                    // street façade or create a second ground-floor shop.
                    run.end = band.end;
                } else {
                    runs.push(Run {
                        wall,
                        side,
                        face,
                        span,
                        start: band.start,
                        end: band.end,
                    });
                }
            }
        }
        let lot = self.structure.ground().bounds();
        runs.into_iter().map(move |r| {
            let side = usize::from(r.side);
            let axis = side / 2;
            let mut local = [0.; 2];
            local[axis] = r.face as f32 * 0.001;
            local[1 - axis] = (r.span.lo + r.span.hi) as f32 * 0.0005;
            let yaw = [FRAC_PI_2, -FRAC_PI_2, 0., std::f32::consts::PI][side];
            let perimeter = if side.is_multiple_of(2) {
                lot.max[axis]
            } else {
                lot.min[axis]
            };
            let opening = self.portal.openings[side]
                .filter(|_| r.start == 0 && r.face == perimeter)
                .and_then(|slot| {
                    let lo = slot.lo.max(r.span.lo);
                    let hi = slot.hi.min(r.span.hi);
                    (lo < hi).then(|| aperture(side, Aperture { lo, hi }, local[1 - axis]))
                });
            Elevation {
                wall: r.wall,
                along: local[1 - axis],
                opening,
                mid: self.center + self.rot * Vec3::new(local[0], 0., local[1]),
                rot: self.rot * Quat::from_rotation_y(yaw),
                span: (r.span.hi - r.span.lo) as f32 * 0.001,
                side,
                front: r.side == self.front,
                party: r.face == perimeter && self.party & (1 << side) != 0,
                start: r.start,
                end: r.end,
            }
        })
    }
}

pub(super) fn draw(sinks: &mut NgSinks<'_>, mass: Mass, b: &NonGridBuilding, st: &GenreStyle) {
    let trim = color(st.trim_rgb, 1.);
    let accent = color(st.accent_rgb, 1.);
    let base = if b.typology == NonGridTypology::CivicHall {
        color([0.85, 0.82, 0.75], 1.)
    } else {
        color(st.wall_rgb, 1.)
    };
    for f in mass.elevations() {
        let bottom = mass.section.slab(f.start as i8);
        let top = mass.section.slab(f.end as i8);
        let tint = if f.start > 0 && mass.structure.tower {
            mul_tint(base, 0.92)
        } else {
            base
        };
        let u = f.rot * Vec3::X;
        let p = f.mid + Vec3::Y * bottom;
        let dx = u * (0.5 * f.span);
        draw_wall_strip(
            sinks.batch,
            [p - dx, p + dx],
            u,
            top - bottom,
            tint,
            st.wall_surface,
        );
        if !f.party && f.span >= 1.85 {
            bays::draw(
                sinks.batch,
                f,
                bottom,
                mass.section.rise,
                b.use_kind,
                sinks.genre,
                trim,
                accent,
                b.style_hash,
                sinks.site,
            );
        }
    }
}
