//! Exterior columns and flat roofs for apartment stacks with fitted setbacks.

use std::collections::HashMap;

use super::{
    Batch, BuildingKind, BuildingPlan, Lod, Point, RegionalFacade, RoofProfile, SIDES, Vec3,
};

pub(super) struct ApartmentExterior {
    columns: HashMap<Point, u8>,
    storey_height: f32,
    tower: Option<super::tower::TowerSkin>,
    fitted_tower: bool,
    studio_roof: Option<super::studio::StudioRoof>,
}

#[derive(Clone, Copy)]
pub(super) struct Column {
    pub(super) floors: u8,
    pub(super) neighbors: [u8; 4],
}

impl Column {
    pub(super) fn exterior_at(self, level: u8) -> [bool; 4] {
        self.neighbors.map(|neighbor| neighbor <= level)
    }
}

impl ApartmentExterior {
    pub(super) fn from_plan(plan: &BuildingPlan, facade: &RegionalFacade) -> Option<Self> {
        if plan.kind != BuildingKind::Apartment || plan.storeys < 2 {
            return None;
        }
        let storeys = plan.resolved_storeys.as_deref()?;
        if facade.tower.is_none()
            && !storeys
                .floors
                .iter()
                .any(|floor| floor.level > 0 && floor.cells.len() < plan.tiles.len())
        {
            return None;
        }
        let mut columns = plan
            .tiles
            .iter()
            .copied()
            .map(|point| (point, 1))
            .collect::<HashMap<_, _>>();
        for level in 1..plan.storeys {
            let floor = storeys.floor(i8::try_from(level).ok()?)?;
            if floor.cells.is_empty() {
                return None;
            }
            for cell in &floor.cells {
                // Stair openings have no walkable slab but remain inside the
                // enclosing walls of their storey.
                let covered = columns.get_mut(&cell.point)?;
                if *covered != level {
                    return None;
                }
                *covered = level + 1;
            }
        }
        Some(Self {
            columns,
            storey_height: facade.storey_height,
            tower: facade.tower,
            fitted_tower: facade.tower_schedule.is_some(),
            studio_roof: facade
                .studio
                .as_ref()
                .and_then(|_| super::studio::StudioRoof::new(plan)),
        })
    }

    pub(super) fn column(&self, point: Point) -> Column {
        let neighbors = SIDES.map(|(dx, dy)| {
            self.columns
                .get(&Point::new(point.x + dx, point.y + dy))
                .copied()
                .unwrap_or(0)
        });
        Column {
            floors: self.columns[&point],
            neighbors,
        }
    }

    pub(super) fn cap(
        &self,
        roof: &RoofProfile<'_>,
        batch: &mut Batch,
        point: Point,
        base: Vec3,
        column: Column,
        lod: Lod,
    ) {
        let deck = base + Vec3::Y * (self.storey_height * f32::from(column.floors));
        let sides = column.exterior_at(column.floors - 1);
        if let Some(studio) = &self.studio_roof {
            studio.cap(batch, deck, point, column.floors, sides);
        } else if let Some(tower) = &self.tower {
            tower.roof(batch, roof, deck, sides, column.floors, self.fitted_tower);
        } else {
            roof.flat_tile_at(batch, point, deck, sides, lod);
        }
    }
}

#[cfg(test)]
pub(super) fn fixture() -> BuildingPlan {
    use worldgen::{
        RoomKind, StorefrontPlan,
        storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan},
    };

    let id = Point::new(-3, -5);
    let tiles = (-4..=5)
        .flat_map(|x| (-5..=3).map(move |y| Point::new(x, y)))
        .collect::<Vec<_>>();
    let floors = (0..4)
        .map(|level| FloorPlan {
            edges: Vec::new(),
            level,
            cells: tiles
                .iter()
                .copied()
                .filter(|point| match level {
                    2 => point.y >= -2 && (-3..=4).contains(&point.x),
                    3 => point.y >= 0 && (-1..=2).contains(&point.x),
                    _ => true,
                })
                .map(|point| FloorCell {
                    point,
                    kind: if level == 0 && [id, Point::new(1, -5)].contains(&point) {
                        FloorCellKind::Door
                    } else if level > 0 && point == Point::new(0, 1) {
                        FloorCellKind::Opening
                    } else {
                        FloorCellKind::Room(RoomKind::Circulation)
                    },
                })
                .collect(),
            props: Vec::new(),
        })
        .collect();
    BuildingPlan {
        id,
        kind: BuildingKind::Apartment,
        storeys: 4,
        door: id,
        supply: Point::new(-2, -3),
        tiles,
        room_tiles: Vec::new(),
        props: Vec::new(),
        resolved_storeys: Some(Box::new(BuildingStoreys {
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            upper_home: Default::default(),
            lodging: Default::default(),
            seating: Default::default(),
            id,
            floors,
            stairs: Vec::new(),
        })),
        dwellings: Vec::new(),
        detached_family: None,
        storefront: Some(StorefrontPlan {
            entrance: Point::new(1, -5),
            stockroom_door: Point::new(2, -3),
            frontage_min_x: 0,
            frontage_max_x: 3,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ExteriorLevels, FLOOR, FacadeOutput, FacadeShape, Kit, Role, ground};
    use super::*;

    #[test]
    fn fitted_masks_hide_absent_upper_walls_without_changing_ground_or_first_upper() {
        let plan = fixture();
        let footprint = plan.tiles.iter().copied().collect();
        let kit = Kit::default();
        let facade = RegionalFacade::new(
            &plan,
            &footprint,
            kit.style(Role::Wall),
            kit.style(Role::Door),
            731,
        )
        .unwrap();
        let stack = ApartmentExterior::from_plan(&plan, &facade).unwrap();
        for lod in [Lod::Near, Lod::Mid, Lod::Far] {
            for point in [plan.door, Point::new(1, -5), Point::new(2, -5)] {
                let door = point == plan.door || point == Point::new(1, -5);
                let base = ground(point) + Vec3::Y * FLOOR;
                let column = stack.column(point);
                assert_eq!(column.floors, 2);
                let mut tapered = ExteriorLevels::new(plan.storeys);
                facade.draw_tile(
                    FacadeOutput::Levels(&mut tapered),
                    point,
                    base,
                    FacadeShape::Column {
                        column,
                        grade: true,
                    },
                    lod,
                    door,
                );
                let mut original = ExteriorLevels::new(plan.storeys);
                facade.exterior_tile(&mut original, point, base, column.exterior_at(0), lod, door);
                for level in [0, 1] {
                    assert_eq!(tapered.at(level).positions, original.at(level).positions);
                    assert_eq!(tapered.at(level).colors, original.at(level).colors);
                }
                assert!(!original.at(2).positions.is_empty());
                assert!(tapered.at(2).positions.is_empty());
                assert!(tapered.at(3).positions.is_empty());
            }
            let inset = Point::new(0, -2);
            let column = stack.column(inset);
            let mut level = ExteriorLevels::new(plan.storeys);
            facade.draw_tile(
                FacadeOutput::Levels(&mut level),
                inset,
                ground(inset),
                FacadeShape::Column {
                    column,
                    grade: false,
                },
                lod,
                false,
            );
            assert!(level.at(0).positions.is_empty());
            assert!(level.at(1).positions.is_empty());
            assert!(!level.at(2).positions.is_empty());
            assert!(level.at(3).positions.is_empty());
        }
    }

    #[test]
    fn roof_caps_meet_across_signed_chunk_edges_and_cover_enclosed_stair_openings() {
        let plan = fixture();
        let footprint = plan.tiles.iter().copied().collect();
        let kit = Kit::default();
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
        let seam = |point: Point, lod, floors| {
            let column = stack.column(point);
            assert_eq!(column.floors, floors);
            let mut exterior = ExteriorLevels::new(plan.storeys);
            let origin = ground(point.chunk().origin());
            stack.cap(
                &roof,
                exterior.at(column.floors),
                point,
                ground(point) - origin + Vec3::Y * FLOOR,
                column,
                lod,
            );
            for level in 0..=plan.storeys {
                if level != floors {
                    assert!(exterior.at(level).positions.is_empty());
                }
            }
            let mut edge = exterior
                .at(floors)
                .positions
                .iter()
                .map(|&p| origin + Vec3::from_array(p))
                .filter(|point| (point.x + 0.5).abs() <= 0.0001)
                .map(|point| {
                    (
                        (point.y * 1000.0).round() as i32,
                        (point.z * 1000.0).round() as i32,
                    )
                })
                .collect::<Vec<_>>();
            edge.sort_unstable();
            edge.dedup();
            edge
        };
        for (y, floors) in [(-5, 2), (-2, 3), (1, 4)] {
            assert_ne!(Point::new(-1, y).chunk(), Point::new(0, y).chunk());
            let a = seam(Point::new(-1, y), Lod::Near, floors);
            let b = seam(Point::new(0, y), Lod::Far, floors);
            let deck_y =
                ((FLOOR + facade.storey_height * f32::from(floors)) * 1000.0).round() as i32;
            assert!(a.iter().any(|&(point_y, _)| point_y == deck_y));
            assert_eq!(a, b);
        }
    }
}
