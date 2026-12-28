//! A parcel's oriented box reserves land. The occupied outline may leave
//! part of it open to the sky, and a rear wing may stop below the eaves.
//! This survey is independent of the furniture solver and renderer.
use super::*;
use crate::{
    HighRiseMassingProfile,
    regional::{NonGridTypology, OrientedBox},
};

mod perimeter;
pub use perimeter::WallRun;

#[cfg(test)]
mod tests;

/// The plan is expressed in the same millimetre frame as doors and rooms.
/// An outer bar and up to two rear wings enclose one open-sided yard.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FloorPlate {
    pub main: FloorRect,
    pub wings: [Option<FloorRect>; 2],
    pub front_side: u8,
}

/// Every band is half open in level and has a constant footprint. At
/// most three are needed for the podium, shaft and crown of a tower.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BuildingBand {
    pub start: u8,
    pub end: u8,
    pub plate: FloorPlate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TownStructure {
    bands: [BuildingBand; 3],
    len: u8,
    pub tower: bool,
}

impl NonGridBuilding {
    /// Survey once in millimetres, rounding inward at each lot boundary.
    pub fn lot_half_mm(&self) -> [i32; 2] {
        self.obb.half_extents.map(|v| (v * 1000.).floor() as i32)
    }

    /// One rigid transform for clearance, neighbouring façades and planting.
    pub fn survey_box(&self, r: FloorRect) -> OrientedBox {
        let [x, z] = [0, 1].map(|i| f64::from(r.max[i] + r.min[i]) * 0.0005);
        let (s, c) = self.obb.angle_rad.sin_cos();
        OrientedBox {
            center: [
                self.obb.center[0] + x * c - z * s,
                self.obb.center[1] + x * s + z * c,
            ],
            half_extents: r.size().map(|v| f64::from(v) * 0.0005),
            angle_rad: self.obb.angle_rad,
        }
    }

    /// The cadastral survey includes the yard. After a parcel hit, distinguish
    /// unroofed points without building or locking a room layout.
    pub(crate) fn open_yard(&self, at: Point, clearance: i32) -> bool {
        use NonGridTypology::*;
        if !matches!(
            self.typology,
            PerimeterL | PerimeterU | RowhouseBay | DetachedLCottage
        ) {
            return false;
        }
        let floor = self.structure().ground();
        floor.court().is_some_and(|yard| {
            let local = self.interior_point_mm(at);
            yard.expanded(160).contains(local) && !floor.covers(local, clearance)
        })
    }

    pub fn structure(&self) -> TownStructure {
        TownStructure::fit(self)
    }
}

impl FloorRect {
    /// Quarter turns follow the same positive-Y convention as fitted models.
    pub fn turned(self, turns: u8) -> Self {
        let a = rotate(self.min, turns);
        let b = rotate(self.max, turns);
        Self {
            min: std::array::from_fn(|i| a[i].min(b[i])),
            max: std::array::from_fn(|i| a[i].max(b[i])),
        }
    }

    pub fn area_mm2(self) -> i64 {
        let [a, b] = self.size();
        i64::from(a) * i64::from(b)
    }

    pub(super) fn boundary(self, axis: usize, sign: i32) -> i32 {
        if sign > 0 {
            self.max[axis]
        } else {
            self.min[axis]
        }
    }

    pub(super) fn set_boundary(&mut self, axis: usize, sign: i32, value: i32) {
        if sign > 0 {
            self.max[axis] = value;
        } else {
            self.min[axis] = value;
        }
    }
}

fn front_turns(front: u8) -> u8 {
    match front {
        0 => 1,
        1 => 3,
        2 => 2,
        _ => 0,
    }
}

impl FloorPlate {
    /// Rotate to the construction frame in which the street is at -Z.
    pub fn street_frame(self, r: FloorRect) -> FloorRect {
        r.turned(front_turns(self.front_side))
    }
    fn from_street(front: u8, r: FloorRect) -> FloorRect {
        r.turned(4 - front_turns(front))
    }
    fn bar(front_side: u8, main: FloorRect) -> Self {
        Self {
            main: Self::from_street(front_side, main),
            wings: [None; 2],
            front_side,
        }
    }
    pub fn slabs(self) -> impl Iterator<Item = FloorRect> {
        std::iter::once(self.main).chain(self.wings.into_iter().flatten())
    }
    pub fn bounds(self) -> FloorRect {
        let mut r = self.main;
        for w in self.wings.into_iter().flatten() {
            for i in 0..2 {
                r.min[i] = r.min[i].min(w.min[i]);
                r.max[i] = r.max[i].max(w.max[i]);
            }
        }
        r
    }
    /// The exterior recess. There is no ceiling, slab or façade across its mouth.
    pub fn court(self) -> Option<FloorRect> {
        let [a, b] = self.wings.map(|slot| slot.map(|w| self.street_frame(w)));
        let rear = a.or(b)?;
        let main = self.street_frame(self.main);
        Some(Self::from_street(
            self.front_side,
            FloorRect {
                min: [a.map_or(main.min[0], |w| w.max[0]), main.max[1]],
                max: [b.map_or(main.max[0], |w| w.min[0]), rear.max[1]],
            },
        ))
    }

    /// Axis and sign of the vector from the main bar into either wing.
    pub(super) fn rear(self) -> (usize, i32) {
        (
            usize::from(self.front_side) / 2,
            if self.front_side.is_multiple_of(2) {
                -1
            } else {
                1
            },
        )
    }

    /// Finish planes meet at the rear of the hall. The shared seam is
    /// open until the room solver fits a partition and a real doorway.
    pub fn inner_wings(self) -> [Option<FloorRect>; 2] {
        let (axis, sign) = self.rear();
        self.wings.map(|w| {
            w.map(|outer| {
                let seam = outer.boundary(axis, -sign) - sign * OUTER_WALL_MM;
                let mut r = outer.expanded(-OUTER_WALL_MM);
                r.set_boundary(axis, -sign, seam);
                r
            })
        })
    }

    pub fn covers(self, local: Local, padding: i32) -> bool {
        self.slabs().any(|r| r.expanded(padding).contains(local))
    }

    /// Exact clearance through a concave corner. Testing only the two
    /// endpoints lets an oblique step or camera ray cut through a wall.
    pub fn clear_segment(self, a: Local, b: Local, clearance: i32) -> bool {
        let outer = self.bounds().expanded(-clearance);
        outer.contains(a)
            && outer.contains(b)
            && self
                .court()
                .is_none_or(|c| !c.expanded(clearance).crosses(a, b))
    }

    pub fn encloses(self, r: FloorRect, clearance: i32) -> bool {
        self.bounds().expanded(-clearance).encloses(r)
            && self
                .court()
                .is_none_or(|c| !c.expanded(clearance).intersects(r))
    }
}

impl TownStructure {
    pub fn bands(&self) -> &[BuildingBand] {
        &self.bands[..self.len as usize]
    }
    pub fn level(&self, level: u8) -> Option<FloorPlate> {
        self.bands().iter().find(|b| level < b.end).map(|b| b.plate)
    }
    pub fn ground(&self) -> FloorPlate {
        self.bands[0].plate
    }
    /// Continuous central volume available for the common stair and landing.
    pub fn spine(&self) -> FloorRect {
        self.bands[self.len as usize - 1].plate.main
    }

    fn base(plate: FloorPlate, height: u8) -> Self {
        let first = BuildingBand {
            start: 0,
            end: height,
            plate,
        };
        Self {
            bands: [first; 3],
            len: 1,
            tower: false,
        }
    }

    fn extend(&mut self, plate: FloorPlate, to: u8) {
        let i = self.len as usize;
        let prev = &mut self.bands[i - 1];
        if prev.end >= to {
            return;
        }
        if prev.plate == plate {
            prev.end = to;
            return;
        }
        let start = prev.end;
        self.bands[i] = BuildingBand {
            start,
            end: to,
            plate,
        };
        self.len += 1;
    }

    fn fit(b: &NonGridBuilding) -> Self {
        use NonGridTypology::*;
        let y = b.storeys.max(1);
        let h = b.style_hash;
        let front = b.front_side;
        let [w, d] = oriented_size(b.lot_half_mm(), front_turns(front));
        let full = FloorRect {
            min: [-w, -d],
            max: [w, d],
        };
        let bar = |r| FloorPlate::bar(front, r);
        let rectangular = || Self::base(bar(full), y);
        // Proportions are measured looking in from the street. Leave a
        // furnished main bar, an inhabitable return and a usable yard.
        let (depth, width, side, top) = match b.typology {
            PerimeterL if w >= 4600 && d >= 4200 => (
                (112 * d / 100).max(6000),
                90 * w / 100,
                Some((h >> 17) & 1),
                y.saturating_sub(1).max(2),
            ),
            PerimeterU if w >= 5800 && d >= 4400 => (
                (96 * d / 100).max(6000),
                62 * w / 100,
                None,
                y.saturating_sub(1).max(2),
            ),
            RowhouseBay => (
                (156 * d / 100).max(6100),
                116 * w / 100,
                Some((h >> 14) & 1),
                y.saturating_sub(1).max(1),
            ),
            DetachedLCottage if w >= 3800 && d >= 3400 => (
                (148 * d / 100).max(5700),
                92 * w / 100,
                Some((h >> 18) & 1),
                1,
            ),
            CornerAnchor | CivicHall => return rectangular(),
            _ if (b.typology == SteppedPodiumTower && y >= 4 || y >= 5)
                && w >= 4400
                && d >= 4200 =>
            {
                let hr = HighRiseMassingProfile::for_footprint(
                    b.id,
                    y,
                    w as f32 * 0.002,
                    d as f32 * 0.002,
                    h,
                );
                let mut profile = Self::base(bar(full), hr.podium_storeys);
                profile.tower = true;
                // A setback cannot take the stair core or its lobby. Limit
                // each axis separately on slender parcels.
                let shrink = |offset: i32| {
                    let [x, z] = [w, d].map(|v| (v - offset).max(3750).max(v * 62 / 100));
                    bar(FloorRect {
                        min: [-x, -z],
                        max: [x, z],
                    })
                };
                let setback = (hr.cornice_setback_m * 1000.).round() as i32;
                profile.extend(shrink(setback), y - hr.crown_storeys);
                profile.extend(shrink(setback + (setback * 65 / 100).clamp(550, 1450)), y);
                return profile;
            }
            _ => return rectangular(),
        };
        let entry = Point::new(
            b.door_world.x * 2 - b.approach_world.x,
            b.door_world.y * 2 - b.approach_world.y,
        );
        let street_z = |p| rotate(b.interior_point_mm(p), front_turns(front))[1];
        let seam = (depth - d).max(street_z(entry).max(street_z(b.door_world)) + 950);
        if d - seam < 1580
            || width < 2380
            || 2 * w - width * if side.is_some() { 1 } else { 2 } < 1350
        {
            return rectangular();
        }
        let main = bar(FloorRect {
            max: [w, seam],
            ..full
        });
        let mut ground = main;
        for i in 0..2 {
            if side.is_none_or(|s| s as usize == i) {
                let x = if i == 0 { -w } else { w - width };
                ground.wings[i] = Some(FloorPlate::from_street(
                    front,
                    FloorRect {
                        min: [x, seam],
                        max: [x + width, d],
                    },
                ));
            }
        }
        let mut profile = Self::base(ground, top.min(y));
        profile.extend(main, y);
        profile
    }
}
