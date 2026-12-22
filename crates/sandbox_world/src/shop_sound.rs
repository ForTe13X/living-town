use super::Sandbox;
use crate::acoustics_3d::{
    AcousticMaterial, FloorAcousticQuery, VenueAcousticClass, evaluate_floor_acoustics,
    material_from_step_surface, sample_floor_plan_enclosure, sample_floor_wall_clearance,
};
use worldgen::{
    RoomKind,
    regional::{
        AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION, REAR_SHOP_STAIR_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCellKind, StoreyPosition},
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

    /// Unified `acoustics_3d` floor enclosure, aperture, transmission, and RT60 query for
    /// the active shop floor at the player's position.
    pub fn shop_acoustic_query(&self) -> Option<FloorAcousticQuery> {
        self.shop_acoustic_query_at(StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        })
    }

    pub(crate) fn shop_acoustic_query_at(&self, pos: StoreyPosition) -> Option<FloorAcousticQuery> {
        let fields = self.shop_sound_fields_at(pos)?;
        let surface = if pos.point == self.player() && pos.level == self.player_level() {
            self.rear_shop_surface()
        } else {
            None
        };
        let fallback = if pos.level == 0 {
            AcousticMaterial::Stone
        } else {
            AcousticMaterial::Wood
        };
        let venue = if pos.level == 0 {
            VenueAcousticClass::MarketHall
        } else {
            VenueAcousticClass::Domestic
        };
        let material = material_from_step_surface(surface, fallback);
        Some(evaluate_floor_acoustics(
            fields.inside_fraction,
            venue,
            material,
        ))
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
        let clearance = sample_floor_wall_clearance(plan, center, indoors);
        Some(ShopSoundFields {
            inside_fraction: sample_floor_plan_enclosure(
                center,
                plan,
                |door_pos| self.door_open_at(door_pos),
                indoors,
                |_, _| false,
            ),
            wall_span: clearance.wall_span,
            exterior_wall_clearance: clearance.exterior_wall_clearance,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acoustics_3d::sample_floor_wall_gaps;
    use crate::compat_math::wall_distance;
    use worldgen::{
        Point, RoomKind,
        storeys::{FloorCell, FloorPlan},
    };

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
        let indoors = |p| floor.cell(p).is_some();
        let (all, outside) = sample_floor_wall_gaps(&floor, center, indoors);
        assert_eq!(all, [Some(4), Some(0), Some(3), Some(3)]);
        assert_eq!(outside, [Some(4), Some(4), Some(3), Some(3)]);
        assert_eq!(wall_distance(all, false, false), 5);
        assert_eq!(wall_distance(outside, false, true), 3);

        let unified = sample_floor_wall_clearance(&floor, center, indoors);
        assert_eq!(unified.wall_span, 5);
        assert_eq!(unified.exterior_wall_clearance, 3);
        let enc = sample_floor_plan_enclosure(center, &floor, |_| false, indoors, |_, _| false);
        let query = evaluate_floor_acoustics(
            enc,
            VenueAcousticClass::Domestic,
            material_from_step_surface(Some("Wood"), AcousticMaterial::Wood),
        );
        assert!((query.enclosure_01 - 1.0).abs() < 1e-5);
        assert!(query.estimated_rt60_s >= 0.25 && query.estimated_rt60_s <= 2.8);
    }
}
