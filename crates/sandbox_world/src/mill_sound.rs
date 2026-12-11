use crate::{Sandbox, hotel_sound::enclosure_at};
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

    pub(crate) fn mill_enclosure_at(&self, pos: StoreyPosition) -> Option<f32> {
        let gallery = self.active_mill_gallery_site()?.mill_gallery()?;
        let storeys = self.active_interior()?;
        let level = pos.level;
        let grade = storeys.floor(0)?;
        if level == 0 {
            return Some(crate::hotel_sound::floor_enclosure_at(
                self,
                pos.point,
                grade,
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
        Some(enclosure_at(pos.point, inside, passes))
    }
}
