use super::{Sandbox, WorldSource};
use crate::acoustics_3d::{
    AcousticMaterial, FloorAcousticQuery, VenueAcousticClass, evaluate_floor_acoustics,
    material_from_step_surface, sample_edge_floor_enclosure, sample_floor_plan_enclosure,
};
use worldgen::{
    Point, RoomKind,
    hotel::HotelSpace,
    regional::HOTEL_INTERIOR_REGION_GENERATOR_VERSION,
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

impl Sandbox {
    fn hotel_enclosure_impl(&self, pos: StoreyPosition, require_active_motel: bool) -> Option<f32> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if region.version() < HOTEL_INTERIOR_REGION_GENERATOR_VERSION {
            return None;
        }
        let center = pos.point;
        let level = pos.level;
        let check_motel = !require_active_motel
            || self.active_building_kind() == Some(worldgen::BuildingKind::Motel);
        if check_motel && let Some(b) = region.motel_building_on(center, level) {
            let g = b.gallery()?;
            let floor = b.floor_on(level)?;
            return Some(sample_floor_plan_enclosure(
                center,
                floor,
                |door_pos| self.door_open_at(door_pos),
                |p| {
                    if level == 1 {
                        g.room_at(p)
                            .is_some_and(|kind| kind != RoomKind::Circulation)
                    } else {
                        b.site.space_at(self.seed(), p).is_some()
                    }
                },
                |_, _| false,
            ));
        }
        let (plan, outdoor_terraces) = if let Some(b) = region.hall_hotel_building_on(center, level)
        {
            (b.plan(), None)
        } else {
            let b = region.hotel_building_on(center, level)?;
            (b.plan(), Some(b.site))
        };
        let floor = plan.resolved_storeys.as_ref()?.floor(level)?;
        let interior = |p| match outdoor_terraces {
            None => floor.cell(p).is_some(),
            Some(site) => {
                floor.cell(p) == Some(FloorCellKind::Opening)
                    || !matches!(
                        site.space_at(self.seed(), p, level),
                        None | Some(HotelSpace::Terrace | HotelSpace::Balcony { .. })
                    )
            }
        };
        Some(sample_edge_floor_enclosure(
            center,
            floor,
            |door_pos| self.door_open_at(door_pos),
            interior,
        ))
    }

    /// Sample this storey's generated enclosure and the current state of its doors.
    /// Open-air galleries, terraces and private balconies return zero.
    pub fn hotel_inside_fraction(&self) -> Option<f32> {
        self.hotel_enclosure_impl(
            StoreyPosition {
                point: self.player(),
                level: self.player_level(),
            },
            true,
        )
    }

    /// Sample acoustic enclosure at an arbitrary world `StoreyPosition` inside a hotel or motel.
    pub(crate) fn hotel_enclosure_at(&self, pos: StoreyPosition) -> Option<f32> {
        self.hotel_enclosure_impl(pos, false)
    }

    /// Unified `acoustics_3d` floor enclosure, aperture, transmission, and RT60 query for
    /// an active hotel, hall-hotel, or motel at the player's position.
    pub fn hotel_acoustic_query(&self) -> Option<FloorAcousticQuery> {
        let enclosure = self.hotel_inside_fraction()?;
        let material =
            material_from_step_surface(self.gallery_motel_step_surface(), AcousticMaterial::Wood);
        Some(evaluate_floor_acoustics(
            enclosure,
            VenueAcousticClass::Domestic,
            material,
        ))
    }

    pub fn hotel_acoustic_query_at(&self, pos: StoreyPosition) -> Option<FloorAcousticQuery> {
        let enclosure = self.hotel_enclosure_at(pos)?;
        let surface = if pos.point == self.player() && pos.level == self.player_level() {
            self.gallery_motel_step_surface()
        } else {
            None
        };
        let material = material_from_step_surface(surface, AcousticMaterial::Wood);
        Some(evaluate_floor_acoustics(
            enclosure,
            VenueAcousticClass::Domestic,
            material,
        ))
    }

    /// Follow the built gallery finish and the fitted carpet and ceramic bathroom floor.
    pub fn gallery_motel_step_surface(&self) -> Option<&'static str> {
        if self.active_building_kind() != Some(worldgen::BuildingKind::Motel) {
            return None;
        }
        let WorldSource::Region(r) = self.worldgen() else {
            return None;
        };
        let p = self.player();
        let level = self.player_level();
        let b = r.motel_building_on(p, level)?;
        let g = b.gallery()?;
        let kind = if level == 1 {
            g.room_at(p)?
        } else {
            b.site.space_at(self.seed(), p)?.room_kind()
        };
        match kind {
            RoomKind::Circulation => Some(match g.finish {
                worldgen::motel::GalleryDeckFinish::Boards => "Wood",
                worldgen::motel::GalleryDeckFinish::Tile => "Ceramic",
                worldgen::motel::GalleryDeckFinish::Concrete => "Concrete",
            }),
            RoomKind::Rest => Some("Carpet"),
            RoomKind::Bath => Some("Ceramic"),
            _ => None,
        }
    }
}

/// Floors with full-cell walls can also use walls, windows and doors on cell edges.
/// Delegates directly to `acoustics_3d::sample_floor_plan_enclosure` (retained for `cinema`).
pub(super) fn floor_enclosure(
    world: &Sandbox,
    floor: &FloorPlan,
    indoors: impl Fn(Point) -> bool,
) -> f32 {
    sample_floor_plan_enclosure(
        world.player(),
        floor,
        |door_pos| world.door_open_at(door_pos),
        indoors,
        |_, _| false,
    )
}
