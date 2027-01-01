//! Locate the hand on the built rail, in metres from the lower
//! landing. Tread numbers keep contact continuous around a spiral.
use super::{BuildingKind, Point, StairFlight};
use bevy::prelude::*;

pub(in crate::assembly_view) const TOP: f32 = 0.94;
pub(in crate::assembly_view) const WIDTH: f32 = 0.42;

/// Treads and their side members use the same change of slope.
pub(in crate::assembly_view) fn rise_at(kind: BuildingKind, t: f32) -> f32 {
    if matches!(kind, BuildingKind::Motel | BuildingKind::Hotel) {
        sandbox_world::compat_math::flight_rise(t, true)
    } else {
        t
    }
}

pub(in crate::assembly_view) struct Stringer {
    pub low: Vec3,
    pub high: Vec3,
    pub kind: BuildingKind,
}

impl Stringer {
    pub(in crate::assembly_view) fn at(&self, t: f32) -> Vec3 {
        let h = rise_at(self.kind, t);
        self.low
            .lerp(self.high, t)
            .with_y(self.low.y + (self.high.y - self.low.y) * h)
    }

    pub(in crate::assembly_view) fn segments(&self) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
        let n = if matches!(self.kind, BuildingKind::Hotel | BuildingKind::Motel) {
            3
        } else {
            1
        };
        (0..n).map(move |i| {
            (
                self.at(i as f32 / n as f32),
                self.at((i + 1) as f32 / n as f32),
            )
        })
    }
}

#[derive(Clone, Copy)]
pub(in crate::assembly_view) struct Lane {
    pub shift: Vec3,
    pub half_span: f32,
    pub top: f32,
    pub sides: [bool; 2],
}

impl Lane {
    pub(super) fn standard() -> Self {
        Self {
            shift: Vec3::ZERO,
            half_span: WIDTH,
            top: TOP,
            sides: [true; 2],
        }
    }

    /// Motel galleries can have paired flights. Move a lane clear of its
    /// exterior wall and leave the shared edge open.
    pub(in crate::assembly_view) fn gallery(
        flight: &StairFlight,
        adjacent: &[StairFlight],
        inside: impl Fn(Point) -> bool,
    ) -> Self {
        let mut shift = Vec3::ZERO;
        let run = crate::assembly_view::ground_rel(flight.upper.point, flight.lower.point);
        let left = Vec3::Y.cross(run).normalize_or_zero();
        let sides = [left, -left].map(|out| {
            let offset =
                |p: Point| Point::new(p.x + out.x.round() as i32, p.y + out.z.round() as i32);
            if inside(offset(flight.treads[1])) {
                shift -= out * 0.08;
            }
            let other = offset(flight.lower.point);
            !adjacent.iter().any(|s| s.lower.point == other)
        });
        Self {
            shift,
            half_span: 0.475 * if shift == Vec3::ZERO { 1. } else { 0.91 },
            top: 0.963,
            sides,
        }
    }

    pub(super) fn for_motel(world: &sandbox_world::Sandbox, flight: &StairFlight) -> Option<Self> {
        let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        let site = region.motel_parcel_at(flight.lower.point)?;
        let outline = site.gallery()?;
        Some(Self::gallery(flight, &outline.stairs, |p| {
            site.site.space_at(world.seed(), p).is_some()
        }))
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Contact {
    pub hand: usize,
    pub point: Vec3,
    pub forward: Vec3,
    pub weight: f32,
}

/// A continuous length of rail with equally spaced joints. Every
/// point is on the centre line of an actual handrail member.
pub(in crate::assembly_view) struct Rail {
    pub right: bool,
    pub start: usize,
    pub count: usize,
    pub points: Vec<Vec3>,
}

impl Rail {
    pub(super) fn contact(
        &self,
        board: f32,
        up: bool,
        root: Vec3,
        facing: Vec3,
    ) -> Option<Contact> {
        let hand = usize::from(self.right == up);
        let segments = self.points.len().checked_sub(1)? as f32;
        let span = self.points.first()?.xz().distance(self.points.get(1)?.xz());
        let length = segments * span;
        let arc = (board - self.start as f32) * length / self.count as f32;
        // Reach up the flight. Descending, keep the hand closer to the
        // hip so the last straightening of the knee leaves room at the elbow.
        let at = arc + if up { 0.29 } else { -0.035 };
        if !(0.0..length).contains(&at) {
            return None;
        }
        let p = at / span;
        let i = (p as usize).min(self.points.len() - 2);
        let t = p - i as f32;
        let point = self.points[i].lerp(self.points[i + 1], t);
        let tangent = |j: usize| {
            (self.points[(j + 1).min(self.points.len() - 1)] - self.points[j.saturating_sub(1)])
                .normalize_or_zero()
        };
        let axis = tangent(i).lerp(tangent(i + 1), t).normalize_or_zero();
        let forward = if up { axis } else { -axis };
        let dot = forward.xz().normalize_or_zero().dot(facing.xz());
        let fade = |x: f32| {
            let u = x.clamp(0., 1.);
            u * u * (3. - 2. * u)
        };
        let weight =
            fade(arc.min(length - arc).min(at).min(length - at) / 0.43) * fade((dot - 0.3) / 0.5);
        (weight > 0.).then_some(Contact {
            hand,
            point: point - root,
            forward,
            weight,
        })
    }
}
