use crate::{
    Sandbox, WorldSource,
    acoustics_3d::{
        AcousticMaterial, FloorAcousticQuery, VenueAcousticClass, evaluate_floor_acoustics,
        material_from_step_surface, sample_floor_plan_enclosure,
    },
};
use worldgen::{
    BuildingKind, RoomKind,
    regional::COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION,
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

impl Sandbox {
    fn clinical_floor(&self) -> Option<&FloorPlan> {
        if self.generation_version() < COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION
            || self.active_building_kind() != Some(BuildingKind::Hospital)
        {
            return None;
        }
        self.active_interior()?.floor(self.player_level())
    }

    /// Resolve the fitted finish underfoot, including continuous internal thresholds.
    pub fn clinical_step_surface(&self) -> Option<&'static str> {
        let floor = self.clinical_floor()?;
        let point = self.player();
        let hard_floor = |cell| {
            matches!(
                cell,
                Some(FloorCellKind::Room(
                    RoomKind::Ward
                        | RoomKind::Examination
                        | RoomKind::Nursing
                        | RoomKind::Circulation
                        | RoomKind::Storage
                ))
            )
        };
        let cell = floor.cell(point);
        let hard_threshold = cell == Some(FloorCellKind::Door)
            && [(1, 0), (0, 1)].into_iter().any(|(dx, dy)| {
                hard_floor(floor.cell(worldgen::Point::new(point.x - dx, point.y - dy)))
                    && hard_floor(floor.cell(worldgen::Point::new(point.x + dx, point.y + dy)))
            });
        (hard_floor(cell) || hard_threshold).then_some("Ceramic")
    }

    pub fn clinical_inside_fraction(&self) -> Option<f32> {
        self.clinical_enclosure_at(StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        })
    }

    /// Unified `acoustics_3d` floor enclosure, aperture, transmission, and RT60 query for
    /// the active hospital floor at the player's position.
    pub fn clinical_acoustic_query(&self) -> Option<FloorAcousticQuery> {
        self.clinical_acoustic_query_at(StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        })
    }

    pub(crate) fn clinical_acoustic_query_at(
        &self,
        pos: StoreyPosition,
    ) -> Option<FloorAcousticQuery> {
        let enclosure = self.clinical_enclosure_at(pos)?;
        let surface = if pos.point == self.player() && pos.level == self.player_level() {
            self.clinical_step_surface()
        } else {
            None
        };
        let material = material_from_step_surface(surface, AcousticMaterial::Stone);
        Some(evaluate_floor_acoustics(
            enclosure,
            VenueAcousticClass::MarketHall,
            material,
        ))
    }

    pub(crate) fn clinical_enclosure_at(&self, pos: StoreyPosition) -> Option<f32> {
        let floor = if pos.level == self.player_level() && pos.point == self.player() {
            self.clinical_floor()?
        } else if self.generation_version() >= COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION
            && self.active_building_kind() == Some(BuildingKind::Hospital)
        {
            self.active_interior()?.floor(pos.level)?
        } else {
            return None;
        };
        let screens = match (self.worldgen(), self.active_building_plan()) {
            (WorldSource::Region(region), Some(room)) => region
                .medical_exam_privacy_edges(room.id, floor.level)
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        Some(sample_floor_plan_enclosure(
            pos.point,
            floor,
            |door_pos| self.door_open_at(door_pos),
            |point| floor.cell(point).is_some(),
            |a, b| screens.contains(&[a.min(b), a.max(b)]),
        ))
    }
}
