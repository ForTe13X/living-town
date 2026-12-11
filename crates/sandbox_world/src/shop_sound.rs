use super::Sandbox;
use crate::compat_math::wall_distance;
use worldgen::{
    Point, RoomKind,
    regional::{
        AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION, REAR_SHOP_STAIR_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

/// Listener values on an active shop floor. The wall searches sample this
/// building's modeled walls. Another parcel's facade can contribute in the
/// reference game's continuous map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShopSoundFields {
    pub inside_fraction: f32,
    pub wall_span: u16,
    pub exterior_wall_clearance: u16,
}

impl Sandbox {
    /// Replacement kit materials for the occupied cells of a rear-entry shop.
    pub fn rear_shop_surface(&self) -> Option<&'static str> {
        if self.generation_version() < REAR_SHOP_STAIR_REGION_GENERATOR_VERSION {
            return None;
        }
        let access = self.active_shop_access()?;
        if !(access.rises_toward_frontage() || access.is_transverse_rear_court()) {
            return None;
        }
        let point = self.player();
        let level = self.player_level();
        let plan = self.active_interior()?;
        let cell = plan.floor(level)?.cell(point)?;
        if !cell.walkable() {
            return None;
        }
        if access.is_exterior_stair_cell(point, level) {
            let on_flight = level == 1
                || plan
                    .stairs
                    .iter()
                    .any(|flight| flight.lower.point == point || flight.treads.contains(&point));
            return Some(if on_flight { "Metal" } else { "Gravel" });
        }
        Some(match cell {
            FloorCellKind::Room(RoomKind::Rest) => "Carpet",
            FloorCellKind::Room(RoomKind::Kitchen | RoomKind::Bath) => "Ceramic",
            _ if level == 0 => "Concrete",
            _ => "Wood",
        })
    }

    pub fn shop_sound_fields(&self) -> Option<ShopSoundFields> {
        self.shop_sound_fields_at(StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        })
    }

    pub(crate) fn shop_sound_fields_at(&self, pos: StoreyPosition) -> Option<ShopSoundFields> {
        if self.generation_version() < AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION {
            return None;
        }
        let crate::WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let building_id = region.building_id_at(pos.point)?;
        let access = region.shop_access_at(building_id)?;
        let center = pos.point;
        let level = pos.level;
        let plan = self
            .active_interior()
            .filter(|_| {
                self.active_building_plan()
                    .is_some_and(|b| b.id == building_id)
            })
            .and_then(|p| p.floor(level))?;
        let indoors = |at| plan.cell(at).is_some() && !access.is_exterior_stair_cell(at, level);
        let (all, facades) = wall_gaps(plan, center, indoors);
        Some(ShopSoundFields {
            inside_fraction: crate::hotel_sound::floor_enclosure_at(
                self,
                center,
                plan,
                indoors,
                |_, _| false,
            ),
            wall_span: wall_distance(all, !indoors(center), false),
            exterior_wall_clearance: wall_distance(facades, !indoors(center), true),
        })
    }
}

fn wall_gaps(
    floor: &FloorPlan,
    center: Point,
    indoors: impl Fn(Point) -> bool,
) -> ([Option<u8>; 4], [Option<u8>; 4]) {
    let mut all = [None; 4];
    let mut facades = [None; 4];
    for (i, (dx, dy)) in [(-1, 0), (1, 0), (0, -1), (0, 1)].into_iter().enumerate() {
        let advance = |p: Point| Point::new(p.x + dx, p.y + dy);
        let mut here = center;
        for gap in 0..32 {
            let next = advance(here);
            if next.x.div_euclid(8).abs_diff(center.x.div_euclid(8)) > 3
                || next.y.div_euclid(8).abs_diff(center.y.div_euclid(8)) > 3
            {
                break;
            }
            // Older shop partitions occupy a whole cell. Measure to its near
            // face and use the far side to distinguish a facade from a divider.
            let facing = if floor.edge_between(here, next).is_some() {
                Some(indoors(here) != indoors(next))
            } else if matches!(
                floor.cell(next),
                Some(FloorCellKind::Wall | FloorCellKind::Door)
            ) {
                Some(indoors(here) != indoors(advance(next)))
            } else {
                None
            };
            if let Some(facade) = facing {
                all[i].get_or_insert(gap);
                if facade {
                    facades[i] = Some(gap);
                    break;
                }
            }
            here = next;
        }
    }
    (all, facades)
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{RoomKind, storeys::FloorCell};

    #[test]
    fn internal_divider_changes_the_short_span_while_the_facade_stays_put() {
        let mut floor = FloorPlan {
            level: 1,
            cells: Vec::new(),
            edges: Vec::new(),
            props: Vec::new(),
        };
        for x in -5..=5 {
            for y in -4..=4 {
                let point = Point::new(x, y);
                let kind = if x == 1 || x.abs() == 5 || y.abs() == 4 {
                    FloorCellKind::Wall
                } else {
                    FloorCellKind::Room(RoomKind::Living)
                };
                floor.cells.push(FloorCell { point, kind });
            }
        }
        let center = Point::new(0, 0);
        let (all, outside) = wall_gaps(&floor, center, |p| floor.cell(p).is_some());
        assert_eq!(all, [Some(4), Some(0), Some(3), Some(3)]);
        assert_eq!(outside, [Some(4), Some(4), Some(3), Some(3)]);
        assert_eq!(wall_distance(all, false, false), 5);
        assert_eq!(wall_distance(outside, false, true), 3);
    }
}
