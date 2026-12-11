//! Vertical sight intervals through a clinical floor, measured from the player's tile.
//! Each horizontal bearing reaches the exterior through an aperture or ends at a wall.
use super::*;

pub(super) const BINS: usize = 1024;
pub(super) const EYE_HEIGHT: f32 = 1.60;
pub(super) const BLOCKED: [f32; 2] = [1., -1.];

pub(super) fn applies(version: u32, occupied: Option<BuildingKind>) -> bool {
    version >= worldgen::regional::OPEN_WARD_REGION_GENERATOR_VERSION
        && occupied == Some(BuildingKind::Hospital)
}

#[derive(Clone, Copy)]
pub(crate) struct Window {
    pub sill: f32,
    pub head: f32,
    pub half_width: f32,
}

pub(crate) fn window(
    floor: &FloorPlan,
    wall: Point,
    normal: (i32, i32),
    door: Point,
    cadence: i32,
    wall_height: f32,
) -> Option<Window> {
    let (dx, dy) = normal;
    let along = if dx == 0 {
        wall.x - door.x
    } else {
        wall.y - door.y
    };
    let outside = Point::new(wall.x + dx, wall.y + dy);
    (floor.cell(wall) == Some(FloorCellKind::Wall)
        && floor.cell(outside).is_none()
        && along.rem_euclid(cadence) == 0)
        .then_some(Window {
            sill: wall_height * 0.62 - 0.59,
            head: wall_height * 0.62 + 0.59,
            half_width: 0.39,
        })
}

pub(super) struct FloorSight<'a> {
    pub floor: &'a FloorPlan,
    pub door: Point,
    pub cadence: i32,
    pub wall_height: f32,
}

impl FloorSight<'_> {
    pub fn bearings(&self, eye: Point, open: impl Fn(Point) -> bool) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(BINS * 8);
        for index in 0..BINS {
            let angle = (index as f32 + 0.5) * std::f32::consts::TAU / BINS as f32;
            let (sin, cos) = angle.sin_cos();
            for value in self.trace(eye, Vec2::new(cos, sin), &open) {
                bytes.extend(value.to_le_bytes());
            }
        }
        bytes
    }

    fn trace(&self, eye: Point, dir: Vec2, open: &impl Fn(Point) -> bool) -> [f32; 2] {
        let mut cell = eye;
        let step = dir.signum().as_ivec2();
        let delta = dir.recip().abs();
        let mut next = delta * 0.5;
        let mut span = [-10000.0_f32, 10000.0_f32];
        loop {
            let cross_x = next.x < next.y;
            let distance = next.min_element();
            let (dx, dy, tangent_offset) = if cross_x {
                next.x += delta.x;
                (step.x, 0, dir.y * distance - (cell.y - eye.y) as f32)
            } else {
                next.y += delta.y;
                (0, step.y, dir.x * distance - (cell.x - eye.x) as f32)
            };
            let to = Point::new(cell.x + dx, cell.y + dy);
            let mut aperture = |half_width: f32, sill: f32, head: f32| {
                if tangent_offset.abs() >= half_width {
                    return false;
                }
                span[0] = span[0].max((sill - EYE_HEIGHT) / distance);
                span[1] = span[1].min((head - EYE_HEIGHT) / distance);
                span[0] < span[1]
            };
            if let Some(edge) = self.floor.edge_between(cell, to) {
                let pass = match edge.kind {
                    FloorEdgeKind::Wall => false,
                    FloorEdgeKind::Window => aperture(0.39, 0.90, self.wall_height - 0.42),
                    FloorEdgeKind::Door { anchor } => open(anchor) && aperture(0.44, 0., 2.05),
                };
                if !pass {
                    return BLOCKED;
                }
            }
            match self.floor.cell(to) {
                None => return span,
                Some(FloorCellKind::Wall) => {
                    let Some(w) = window(
                        self.floor,
                        to,
                        (dx, dy),
                        self.door,
                        self.cadence,
                        self.wall_height,
                    ) else {
                        return BLOCKED;
                    };
                    // The occupied-room finish puts the opening at this face
                    // of the wall cell. The actual frame covers its final 24 mm.
                    if !aperture(w.half_width - 0.024, w.sill, w.head) {
                        return BLOCKED;
                    }
                    return span;
                }
                Some(FloorCellKind::Door) => {
                    if !open(to) || !aperture(0.44, 0., 2.05) {
                        return BLOCKED;
                    }
                }
                Some(FloorCellKind::Room(_) | FloorCellKind::Opening) => {}
            }
            cell = to;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::FloorCell;

    fn rotate(mut p: IVec2, turns: u8) -> IVec2 {
        for _ in 0..turns {
            p = IVec2::new(-p.y, p.x);
        }
        p
    }

    #[test]
    fn glazing_and_thresholds_respect_bearing_height_and_solid_corners() {
        let eye = Point::new(241000, -382000);
        for turns in 0..4 {
            let at = |x, y| {
                let r = rotate(IVec2::new(x, y), turns);
                Point::new(eye.x + r.x, eye.y + r.y)
            };
            let mut cells = Vec::new();
            for x in -3_i32..=3 {
                for y in -2_i32..=2 {
                    let kind = if (x, y) == (0, -2) {
                        FloorCellKind::Door
                    } else if x.abs() == 3 || y.abs() == 2 {
                        FloorCellKind::Wall
                    } else {
                        FloorCellKind::Room(RoomKind::Ward)
                    };
                    cells.push(FloorCell {
                        point: at(x, y),
                        kind,
                    });
                }
            }
            cells.sort_by_key(|c| c.point);
            let floor = FloorPlan {
                level: 2,
                cells,
                props: vec![],
                edges: vec![],
            };
            let sight = FloorSight {
                floor: &floor,
                door: at(0, -2),
                cadence: 4,
                wall_height: 2.9,
            };
            let clear = |x, y, height, door_open| {
                let delta = rotate(IVec2::new(x, y), turns).as_vec2();
                let span = sight.trace(eye, delta.normalize(), &|p| door_open && p == at(0, -2));
                let slope = (height - EYE_HEIGHT) / delta.length();
                slope >= span[0] && slope <= span[1]
            };
            assert!(
                clear(0, 4, EYE_HEIGHT, false),
                "closed clear glazing admits sight"
            );
            assert!(
                !clear(2, 3, EYE_HEIGHT, false),
                "the adjacent opaque face blocks sight"
            );
            assert!(
                !clear(5, 3, EYE_HEIGHT, false),
                "the corner cannot leak daylight"
            );
            assert!(
                !clear(0, 4, -2.9, false),
                "the lower facade is below the sill"
            );
            assert!(
                clear(0, 24, -2.9, false),
                "sufficiently distant lower ground can be seen through the aperture"
            );
            assert!(!clear(0, 4, 5., false), "the lintel hides upper surfaces");
            assert!(!clear(0, -5, EYE_HEIGHT, false));
            assert!(clear(0, -5, EYE_HEIGHT, true));
            assert!(!clear(0, -5, 4., true));
        }
    }

    #[test]
    fn leaving_the_clinical_floor_and_archived_versions_use_the_normal_view() {
        let v = worldgen::regional::OPEN_WARD_REGION_GENERATOR_VERSION;
        assert!(applies(v, Some(BuildingKind::Hospital)));
        assert!(!applies(v - 1, Some(BuildingKind::Hospital)));
        assert!(!applies(v, Some(BuildingKind::House)));
        assert!(!applies(v, None));
    }
}
