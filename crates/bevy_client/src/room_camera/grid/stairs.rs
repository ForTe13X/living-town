//! Frame a body inside a signed stair opening. Choose the clearer
//! landing once for the entire flight. Reversing travel retraces the
//! same lens path, even if a wall blocks one end of the stair.
use super::{Sight, automatic};
use crate::Expedition;
use bevy::prelude::*;
use worldgen::storeys::{StairFlight, StoreyPosition};

const ARM: f32 = 2.45;

#[derive(Clone, Copy)]
struct Run {
    start: Vec3,
    along: Vec3,
    length: f32,
    height: f32,
}

impl Run {
    fn new(start: Vec3, end: Vec3) -> Option<Self> {
        let horizontal = (end - start).with_y(0.);
        let along = horizontal.try_normalize()?;
        Some(Self {
            start,
            along,
            length: horizontal.length(),
            height: end.y - start.y,
        })
    }

    fn pose(self, feet: Vec3, low: f32, high: f32) -> Transform {
        // Each landing extends half a tile beyond its centre. The three
        // tread cells in between carry the rise. Keep the eye inside the
        // opening until the line of sight clears the slab.
        let travel = (feet - self.start).dot(self.along).clamp(0., self.length);
        let distance = if high >= low {
            (travel + ARM).min(self.length + high)
        } else {
            (travel - ARM).max(-low)
        };
        let rise = ((distance - 0.5) / (self.length - 1.)).clamp(0., 1.);
        let gap = (distance - travel).abs();
        let lift = (1.4 - gap).clamp(0., 1.);
        let eye = self.start
            + self.along * distance
            + Vec3::Y * (rise * self.height + 1.53 + lift * 0.54);
        let aim = feet + Vec3::Y * (1.10 + 0.35 * lift);
        Transform::from_translation(eye).looking_at(aim, Vec3::Y)
    }
}

pub(crate) fn crossing(exp: &Expedition, flight: StairFlight, feet: Vec3) -> Option<Transform> {
    if !automatic(exp) {
        return None;
    }
    let w = &exp.world;
    let plan = w.active_storeys()?;
    let kind = w.active_building_kind()?;
    let height = |level| crate::assembly_view::storey_elevation(kind, level);
    let base = crate::explorer_position(w).y - height(w.player_level());
    let point = |p: StoreyPosition| {
        crate::ground_rel(p.point, exp.render_origin).with_y(base + height(p.level))
    };
    let run = Run::new(point(flight.lower), point(flight.upper))?;
    let space = |landing: StoreyPosition, sign: f32| {
        let floor = plan.floor(landing.level)?;
        let sight = Sight::from_origin(w, plan, floor, landing.point, None, 1.53);
        let clear = (1..=25)
            .rev()
            .find(|n| {
                let offset = run.along * (*n as f32 * 100. * sign);
                sight.clear([offset.x as i32, offset.z as i32], [0, 0], None)
            })
            .unwrap_or(1);
        Some(clear as f32 * 0.1)
    };
    Some(run.pose(feet, space(flight.lower, -1.)?, space(flight.upper, 1.)?))
}
