//! Facade and roof treatment for resolved tall apartment stacks.

use super::{
    Batch, BuildingKind, BuildingPlan, FRAC_PI_2, FacadeFace, Lod, Quat, RoofProfile, Style,
    Surface, Tint, Vec2, Vec3, color, mix_color, visual_sample,
};

#[path = "tower/fitted.rs"]
mod fitted;
#[path = "tower/room_windows.rs"]
mod room_windows;
pub(super) use room_windows::FacadeSchedule;

const MIN_TOWER_STOREYS: u8 = 7;
const PODIUM_STOREYS: u8 = 2;
const TOWER_SALT: u64 = 0xfbd2_5aa1_4b18_39cb;

#[derive(Clone, Copy)]
pub(super) struct TowerSkin {
    storeys: u8,
    podium: Tint,
    shaft: Tint,
    glass: Tint,
    trim: Tint,
    shade: Tint,
    cadence: i32,
}

pub(super) struct Bay {
    pub(super) level: u8,
    pub(super) height: f32,
    pub(super) axis: i32,
    pub(super) corner: bool,
    pub(super) lod: Lod,
}

impl TowerSkin {
    fn fitted_wall(&self, level: u8, street: bool) -> Tint {
        let [r, g, b, a] = if level < PODIUM_STOREYS {
            self.podium
        } else {
            self.shaft
        };
        let light = if street { 1.03 } else { 0.95 };
        [r * light, g * light, b * light, a]
    }

    pub(super) fn fitted_podium(&self, street: bool) -> Tint {
        self.fitted_wall(0, street)
    }

    pub(super) fn from_plan(
        plan: &BuildingPlan,
        wall: &Style,
        door: &Style,
        seed: u64,
    ) -> Option<Self> {
        if plan.kind != BuildingKind::Apartment || plan.storeys < MIN_TOWER_STOREYS {
            return None;
        }
        let top = i8::try_from(plan.storeys - 1).ok()?;
        plan.resolved_storeys.as_deref()?.floor(top)?;

        let key = visual_sample(seed ^ TOWER_SALT, plan.id);
        let (stone, metal, panes, cornice) = match key % 3 {
            0 => (
                [0.72, 0.68, 0.57],
                [0.43, 0.49, 0.50],
                [0.23, 0.40, 0.45],
                [0.79, 0.77, 0.69],
            ),
            1 => (
                [0.60, 0.44, 0.34],
                [0.53, 0.48, 0.43],
                [0.24, 0.34, 0.38],
                [0.83, 0.72, 0.58],
            ),
            _ => (
                [0.61, 0.68, 0.64],
                [0.47, 0.54, 0.51],
                [0.19, 0.37, 0.41],
                [0.74, 0.79, 0.72],
            ),
        };
        Some(Self {
            storeys: plan.storeys,
            podium: mix_color(wall.color, stone, 0.74),
            shaft: mix_color(wall.color, metal, 0.85),
            glass: mix_color(door.color, panes, 0.90),
            trim: mix_color(wall.accent, cornice, 0.84),
            shade: mix_color(wall.accent, [0.18, 0.24, 0.26], 0.85),
            cadence: if key & 8 == 0 { 2 } else { 3 },
        })
    }

    pub(super) fn wall(&self, level: u8, street: bool) -> Tint {
        let frame = if level < PODIUM_STOREYS {
            self.podium
        } else {
            self.shaft
        };
        color(
            [frame[0], frame[1], frame[2]],
            if street { 1.05 } else { 0.97 },
        )
    }

    pub(super) fn bay(&self, batch: &mut Batch, face: &FacadeFace, bay: Bay) {
        let bottom = f32::from(bay.level) * bay.height;
        let podium = bay.level < PODIUM_STOREYS;
        let crown = bay.level + 1 == self.storeys;
        let strip = |batch: &mut Batch, x, y, depth, width, height, tint| {
            face.panel(
                batch,
                Vec3::new(x, bottom + y, depth),
                Vec2::new(width, height),
                tint,
            );
        };
        if podium {
            strip(batch, 0.0, 0.17, -0.506, 1.0, 0.30, self.shade);
        }
        if bay.level + 1 == PODIUM_STOREYS || crown {
            strip(batch, 0.0, bay.height - 0.15, -0.538, 1.0, 0.23, self.trim);
        }

        if bay.corner || bay.axis.rem_euclid(self.cadence) == 0 {
            // These continuous piers are part of the distant silhouette.
            strip(
                batch,
                -0.40,
                bay.height * 0.5,
                -0.533,
                0.14,
                bay.height,
                self.trim,
            );
            if bay.corner {
                return;
            }
        }

        let (window_y, window_h, window_w) = if podium {
            (bay.height * 0.53, bay.height * 0.60, 0.67)
        } else if crown {
            (bay.height * 0.49, bay.height * 0.58, 0.61)
        } else {
            (bay.height * 0.53, bay.height * 0.75, 0.64)
        };
        strip(
            batch,
            0.0,
            window_y,
            -0.514,
            window_w + 0.10,
            window_h + 0.11,
            self.shade,
        );
        strip(batch, 0.0, window_y, -0.524, window_w, window_h, self.glass);
        if bay.lod != Lod::Far {
            strip(
                batch,
                0.0,
                window_y - window_h * 0.29,
                -0.530,
                window_w,
                0.047,
                self.trim,
            );
        }
        if bay.lod == Lod::Near {
            strip(
                batch,
                -window_w * 0.24,
                window_y + window_h * 0.10,
                -0.532,
                0.056,
                window_h * 0.60,
                self.trim,
            );
        }
    }

    pub(super) fn roof(
        &self,
        batch: &mut Batch,
        roof: &RoofProfile<'_>,
        deck: Vec3,
        sides: [bool; 4],
        level: u8,
        fitted: bool,
    ) {
        let crown = level == self.storeys;
        let top = if crown { 0.53 } else { 0.26 };
        let width = if crown { 0.16 } else { 0.11 };
        let _ = fitted;
        let terrace = if crown {
            [0.36, 0.39, 0.41]
        } else {
            [0.41, 0.42, 0.41]
        };
        let deck_finish = mix_color(roof.roof_tint, terrace, 0.62);
        batch.surface_top(deck, Vec2::ONE, deck_finish, Surface::Felt);
        for (side, exposed) in sides.into_iter().enumerate() {
            if exposed {
                let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
                let at = |x, y, z| deck + rotation * Vec3::new(x, y, z);
                let outer = |x, y| at(x, y, -0.5);
                let inner = |x, y| at(x, y, -0.5 + width);
                let left = if sides[(side + 3) % 4] {
                    -0.5 + width
                } else {
                    -0.5
                };
                let right = if sides[(side + 1) % 4] {
                    0.5 - width
                } else {
                    0.5
                };
                for (low, high, tint) in
                    [(0.0, top - 0.08, self.shaft), (top - 0.08, top, self.trim)]
                {
                    batch.face(
                        [
                            outer(0.5, low),
                            outer(-0.5, low),
                            outer(-0.5, high),
                            outer(0.5, high),
                        ],
                        tint,
                    );
                    batch.face(
                        [
                            inner(left, low),
                            inner(right, low),
                            inner(right, high),
                            inner(left, high),
                        ],
                        tint,
                    );
                }
                // North and south strips own convex corners, leaving one cap
                // surface at each point where the roof rim turns.
                let (left, right) = if side % 2 == 0 {
                    (-0.5, 0.5)
                } else {
                    (left, right)
                };
                let cap = [
                    outer(left, top),
                    inner(left, top),
                    inner(right, top),
                    outer(right, top),
                ];
                if fitted {
                    batch.surface_face(cap, self.trim, Surface::TowerDressedStone);
                } else {
                    batch.face(cap, self.trim);
                }
            }
        }
    }
}

#[cfg(test)]
pub(super) fn fixture() -> BuildingPlan {
    let mut plan = super::apartment_setback::fixture();
    plan.storeys = 8;
    let resolved = plan.resolved_storeys.as_deref_mut().unwrap();
    let upper = resolved.floor(3).unwrap().clone();
    resolved
        .floors
        .extend((4..8).map(|level| worldgen::storeys::FloorPlan {
            edges: Vec::new(),
            level,
            ..upper.clone()
        }));
    plan
}

#[cfg(test)]
mod tests {
    use super::super::{
        ExteriorLevels, FLOOR, FacadeOutput, FacadeShape, Kit, Point, RegionalFacade, Role,
        apartment_setback::ApartmentExterior, ground,
    };
    use super::*;

    #[test]
    fn tall_bays_respect_real_coverage_without_restyling_storefronts() {
        let plan = fixture();
        let kit = Kit::default();
        let wall = kit.style(Role::Wall);
        let door = kit.style(Role::Door);
        let footprint = plan.tiles.iter().copied().collect();
        let with = RegionalFacade::new(&plan, &footprint, wall, door, 731).unwrap();
        let stack = ApartmentExterior::from_plan(&plan, &with).unwrap();
        let mut short = plan.clone();
        short.storeys = 6;
        assert!(TowerSkin::from_plan(&short, wall, door, 731).is_none());
        short.storeys = 8;
        short.resolved_storeys = None;
        assert!(TowerSkin::from_plan(&short, wall, door, 731).is_none());
        let mut base = RegionalFacade::new(&plan, &footprint, wall, door, 731).unwrap();
        base.tower = None;
        let draw = |facade: &RegionalFacade, point, door, lod| {
            let mut levels = ExteriorLevels::new(plan.storeys);
            facade.draw_tile(
                FacadeOutput::Levels(&mut levels),
                point,
                ground(point) + Vec3::Y * FLOOR,
                FacadeShape::Column {
                    column: stack.column(point),
                    grade: true,
                },
                lod,
                door,
            );
            levels
        };
        for lod in [Lod::Near, Lod::Mid, Lod::Far] {
            for (point, door) in [(Point::new(1, -5), true), (Point::new(2, -5), false)] {
                let mut tall = draw(&with, point, door, lod);
                let mut ordinary = draw(&base, point, door, lod);
                assert_eq!(tall.ground.positions, ordinary.ground.positions);
                assert_eq!(tall.ground.colors, ordinary.ground.colors);
                assert_ne!(tall.at(1).colors, ordinary.at(1).colors);
                for level in 2..=plan.storeys {
                    assert!(tall.at(level).positions.is_empty());
                }
            }
        }
        let point = Point::new(0, 0);
        let mut near = draw(&with, point, false, Lod::Near);
        let mut far = draw(&with, point, false, Lod::Far);
        for level in [4, 6, 7] {
            let band = far.at(level);
            let peers = near.at(level);
            assert!(!band.positions.is_empty());
            assert!(peers.positions.len() > band.positions.len());
            assert!(
                band.positions
                    .iter()
                    .all(|vertex| peers.positions.contains(vertex))
            );
            let bottom = FLOOR + f32::from(level) * with.storey_height;
            let top = bottom + with.storey_height;
            assert!(
                band.positions
                    .iter()
                    .all(|vertex| vertex[1] >= bottom - 0.0001 && vertex[1] <= top + 0.0001)
            );
        }
    }

    #[test]
    fn crown_and_terrace_caps_retain_layers_and_share_their_lod_seams() {
        let plan = fixture();
        let kit = Kit::default();
        let footprint = plan.tiles.iter().copied().collect();
        let facade = RegionalFacade::new(
            &plan,
            &footprint,
            kit.style(Role::Wall),
            kit.style(Role::Door),
            731,
        )
        .unwrap();
        let roof = RoofProfile::from_plan(&plan, &kit, Some(&facade));
        let stack = ApartmentExterior::from_plan(&plan, &facade).unwrap();
        let seam = |point: Point, cap_level, lod| {
            let column = stack.column(point);
            assert_eq!(column.floors, cap_level);
            let origin = ground(point.chunk().origin());
            let base = ground(point) - origin + Vec3::Y * FLOOR;
            let mut levels = ExteriorLevels::new(plan.storeys);
            stack.cap(&roof, levels.at(cap_level), point, base, column, lod);
            for level in 0..=plan.storeys {
                assert_eq!(levels.at(level).positions.is_empty(), level != cap_level);
            }
            let mut join = levels
                .at(cap_level)
                .positions
                .iter()
                .map(|&vertex| origin + Vec3::from_array(vertex))
                .filter(|vertex| (vertex.x + 0.5).abs() < 0.0001)
                .map(|vertex| {
                    (
                        (vertex.y * 1000.0).round() as i32,
                        (vertex.z * 1000.0).round() as i32,
                    )
                })
                .collect::<Vec<_>>();
            join.sort_unstable();
            join.dedup();
            join
        };
        for (y, level, rise) in [(-5, 2, 0.26), (-2, 3, 0.26), (0, 8, 0.53)] {
            let west = Point::new(-1, y);
            let east = Point::new(0, y);
            assert_ne!(west.chunk(), east.chunk());
            let near = seam(west, level, Lod::Near);
            let far = seam(east, level, Lod::Far);
            assert_eq!(near, far);
            let deck = FLOOR + f32::from(level) * facade.storey_height;
            assert_eq!(
                near.iter().map(|entry| entry.0).min(),
                Some((deck * 1000.0).round() as i32)
            );
            assert_eq!(
                near.iter().map(|entry| entry.0).max(),
                Some(((deck + rise) * 1000.0).round() as i32)
            );
        }
    }
}
