use super::{Position, Value, json};
use sandbox_world::{Sandbox, WorldSource, inhabitants::Activity};
use serde::Deserialize;
use worldgen::Point;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    site: Point,
    minimum_students: usize,
}

impl Watch {
    pub(super) fn valid_at(self, at: Position) -> bool {
        self.site.in_bounds() && at.level == 0 && (1..=3).contains(&self.minimum_students)
    }

    pub(super) fn sample(self, world: &Sandbox) -> Option<(bool, Value)> {
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        let studio = region.vocational_site(self.site)?;
        if world.active_building_plan()?.id != studio.entrance {
            return None;
        }
        let residents = world.inhabitants();
        let working = |at: Position, point| at.level == 0 && at.point == point;
        let instructor = residents.iter().find(|resident| {
            resident.occupation == "Ceramics instructor"
                && resident.activity == Activity::Working
                && working(resident.at, studio.instructor.contact)
        });
        let students: Vec<_> = residents
            .iter()
            .filter(|resident| {
                resident.occupation == "Ceramics student"
                    && resident.activity == Activity::Working
                    && studio
                        .wheels
                        .iter()
                        .any(|wheel| working(resident.at, wheel.contact))
            })
            .collect();
        Some((
            instructor.is_some() && students.len() >= self.minimum_students,
            json!({"site":self.site,"instructor":instructor,"students":students}),
        ))
    }
}
