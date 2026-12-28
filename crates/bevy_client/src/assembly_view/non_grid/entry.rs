//! A doorway is a single building feature. Bays, podiums and secondary
//! wings can add windows but cannot invent their own street entrances.
use super::*;
use worldgen::regional::town_interior::{TownEntrance, envelope::Facade};

#[derive(Clone, Copy)]
pub(super) struct Site<'a> {
    pub origin: Point,
    pub building: &'a NonGridBuilding,
    pub neighbours: &'a TownEnvelope,
    pub portal: TownEntrance,
    pub base_y: f32,
}

#[derive(Default)]
pub(super) struct Exposure<'a> {
    wall: Option<Facade<'a>>,
    reserved: Option<[f32; 2]>,
}

impl Exposure<'_> {
    pub fn clear(&self, along: f32, half: f32, depth: f32, bottom: f32) -> bool {
        self.wall
            .is_none_or(|face| face.clear(along, half, depth, bottom))
    }

    pub fn overlaps_entry(&self, along: f32, half: f32) -> bool {
        self.reserved
            .is_some_and(|[a, b]| along + half > a && along - half < b)
    }
}

impl<'a> Site<'a> {
    fn centre(self) -> Vec3 {
        let [x, z] = self.building.obb.center;
        Vec3::new(
            (x - f64::from(self.origin.x)) as f32,
            0.,
            (z - f64::from(self.origin.y)) as f32,
        )
    }

    fn wall(self, side: usize) -> (Vec3, Quat) {
        let [hw, hd] = self.building.lot_half_mm().map(|mm| mm as f32 * 0.001);
        let (yaw, extent) = [
            (FRAC_PI_2, hw),
            (-FRAC_PI_2, hw),
            (0., hd),
            (std::f32::consts::PI, hd),
        ][side];
        let rot = Quat::from_rotation_y(-(self.building.obb.angle_rad as f32) + yaw);
        (self.centre() + rot * Vec3::Z * extent, rot)
    }

    pub(super) fn doorway(self, side: usize) -> Option<(Vec3, Quat, f32)> {
        let slot = self.portal.openings[side]?;
        let (at, rot) = self.wall(side);
        let [lo, hi] = elevations::aperture(side, slot, 0.);
        let centre = (lo + hi) * 0.5;
        let width = hi - lo;
        Some((at + rot * Vec3::X * centre, rot, width))
    }

    pub fn exposure(self, centre: Vec3, rot: Quat, y: f32) -> Exposure<'a> {
        let n = rot * Vec3::Z;
        let world = [
            f64::from(self.origin.x) + f64::from(centre.x),
            f64::from(self.origin.y) + f64::from(centre.z),
        ];
        let wall = self
            .neighbours
            .facade(world, [f64::from(n.x), f64::from(n.z)]);
        let mut reserved = None;
        if y < self.base_y + 1. {
            for side in 0..4 {
                let Some((door, orient, width)) = self.doorway(side) else {
                    continue;
                };
                if (orient * Vec3::Z).dot(n) < 0.99 || (door - centre).dot(n).abs() > 0.01 {
                    continue;
                }
                let dx = (door - centre).dot(rot * Vec3::X);
                let pad = width * 0.5 + 0.18;
                reserved = Some([dx - pad, dx + pad]);
                break;
            }
        }
        Exposure {
            wall: Some(wall),
            reserved,
        }
    }

    pub fn draw(self, sinks: &mut NgSinks<'_>, accent: Tint, trim: Tint) {
        let primary = usize::from(self.portal.side);
        for side in 0..4 {
            let Some((at, rot, width)) = self.doorway(side) else {
                continue;
            };
            let place = |batch: &mut Batch, x, y, z, w, h, d, tint, surface| {
                draw_box_projected(
                    batch,
                    at + rot * Vec3::new(x, self.base_y + y, z),
                    rot,
                    Vec3::new(w, h, d),
                    tint,
                    surface,
                );
            };
            let door = color([0.35, 0.20, 0.12], 1.);
            let casing = color([0.17, 0.135, 0.105], 1.);
            let brass = color([0.75, 0.60, 0.27], 1.);
            let exposure = self.exposure(at, rot, self.base_y);
            let flush = !exposure.clear(0., width * 0.5, 0.30, self.base_y);
            let off = if flush { 0.036 } else { 0.17 };
            place(
                sinks.batch,
                0.,
                1.12,
                off,
                width,
                2.24,
                0.06,
                casing,
                Surface::DoorTimber,
            );
            if side != primary {
                // A glazed return wraps to meet the jamb at a corner.
                place(
                    sinks.batch,
                    0.,
                    1.23,
                    off + 0.042,
                    (width - 0.08).max(0.03),
                    1.68,
                    0.024,
                    accent,
                    Surface::FacadeGlass,
                );
                continue;
            }
            let leaves = if width > 1.60 { 2 } else { 1 };
            let pitch = (width - 0.11) / leaves as f32;
            for i in 0..leaves {
                let x = (i as f32 + 0.5 - leaves as f32 * 0.5) * pitch;
                place(
                    sinks.batch,
                    x,
                    1.10,
                    off + 0.04,
                    pitch - 0.024,
                    2.12,
                    0.04,
                    door,
                    Surface::DoorTimber,
                );
                let glass = matches!(
                    self.building.use_kind,
                    ParcelUse::Commercial | ParcelUse::Civic
                );
                let top = if glass { 1.42 } else { 1.62 };
                let h = if glass { 1.11 } else { 0.66 };
                place(
                    sinks.batch,
                    x,
                    top,
                    off + 0.068,
                    pitch - 0.19,
                    h,
                    0.025,
                    accent,
                    Surface::FacadeGlass,
                );
                place(
                    sinks.batch,
                    x,
                    0.43,
                    off + 0.066,
                    pitch - 0.20,
                    0.48,
                    0.025,
                    door,
                    Surface::DoorTimber,
                );
                let hand = if i == 0 { 1. } else { -1. };
                place(
                    sinks.batch,
                    x + hand * (pitch * 0.5 - 0.10),
                    1.,
                    off + 0.11,
                    0.04,
                    0.26,
                    0.064,
                    brass,
                    Surface::Sheet,
                );
            }
            if exposure.clear(0., width * 0.5 + 0.12, 0.42, self.base_y + 2.25) {
                place(
                    sinks.batch,
                    0.,
                    2.30,
                    0.18,
                    width + 0.24,
                    0.14,
                    0.40,
                    trim,
                    Surface::TowerDressedStone,
                );
                place(
                    sinks.bulbs,
                    0.,
                    2.217,
                    0.28,
                    0.32,
                    0.036,
                    0.095,
                    color([0.93, 0.82, 0.51], 1.),
                    Surface::Sheet,
                );
            }
        }
    }
}
