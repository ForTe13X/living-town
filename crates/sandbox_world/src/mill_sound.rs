use crate::{
    Sandbox,
    acoustics_3d::{
        AcousticMaterial, FloorAcousticQuery, VenueAcousticClass, evaluate_floor_acoustics,
        material_from_step_surface, sample_floor_plan_enclosure, sample_grid_enclosure,
    },
};
use worldgen::storeys::StoreyPosition;

impl Sandbox {
    /// The reference has concrete at grade and on the top landing, with an open steel deck between.
    pub fn mill_step_surface(&self) -> Option<&'static str> {
        let gallery = self.active_mill_gallery_site()?.mill_gallery()?;
        let level = self.player_level();
        let at = StoreyPosition {
            point: self.player(),
            level,
        };
        if gallery
            .stairs()
            .iter()
            .any(|s| s.lower.level == level && s.treads.contains(&at.point))
        {
            return Some("Metal");
        }
        if level == 0 {
            return Some("Concrete");
        }
        gallery
            .supports(at)
            .then_some(if level == 1 { "Metal" } else { "Concrete" })
    }

    pub fn mill_inside_fraction(&self) -> Option<f32> {
        self.mill_enclosure_at(StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        })
    }

    /// Unified `acoustics_3d` floor enclosure, aperture, transmission, and RT60 query for
    /// the active mill gallery at the player's position.
    pub fn mill_acoustic_query(&self) -> Option<FloorAcousticQuery> {
        self.mill_acoustic_query_at(StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        })
    }

    pub(crate) fn mill_acoustic_query_at(&self, pos: StoreyPosition) -> Option<FloorAcousticQuery> {
        let enclosure = self.mill_enclosure_at(pos)?;
        let surface = if pos.point == self.player() && pos.level == self.player_level() {
            self.mill_step_surface()
        } else {
            None
        };
        let material = material_from_step_surface(surface, AcousticMaterial::Stone);
        Some(evaluate_floor_acoustics(
            enclosure,
            VenueAcousticClass::Atelier,
            material,
        ))
    }

    pub(crate) fn mill_enclosure_at(&self, pos: StoreyPosition) -> Option<f32> {
        let gallery = self.active_mill_gallery_site()?.mill_gallery()?;
        let storeys = self.active_interior()?;
        let level = pos.level;
        let grade = storeys.floor(0)?;
        if level == 0 {
            return Some(sample_floor_plan_enclosure(
                pos.point,
                grade,
                |door_pos| self.door_open_at(door_pos),
                |p| grade.cell(p).is_some(),
                |_, _| false,
            ));
        }
        let inside = |p| {
            if level == 1 {
                grade.cell(p).is_some()
            } else {
                let at = StoreyPosition { point: p, level };
                gallery.in_room(at)
            }
        };
        let passes = |a, b| inside(a) && inside(b);
        Some(sample_grid_enclosure(pos.point, inside, passes))
    }
}
