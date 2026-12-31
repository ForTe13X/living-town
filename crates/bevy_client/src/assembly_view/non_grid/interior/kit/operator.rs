//! Convert the signed plan into the same local station used by a grid interior.
use super::*;
use crate::assembly_view::fittings::operation::Installation;
use sandbox_world::routines::{FixtureUse, MealTask, atomic::AtomicKind};

impl Fitted {
    fn stance(&self, controls: [Vec3; 2]) -> Vec3 {
        // The shared floor plan certifies this entire lateral range and
        // separates the operator from staff at neighbouring machines.
        use worldgen::regional::town_interior::BenchUse;
        let side = BenchUse::SIDE_MM as f32 * MM;
        let x = (0.5 * (controls[0].x + controls[1].x)).clamp(-side, side);
        self.frame
            .point(Vec3::new(x, 0., BenchUse::DEPTH_MM as f32 * MM))
            .with_y(0.)
    }
}

pub(in crate::assembly_view) fn town_installation(
    world: &Sandbox,
    session: FixtureUse,
) -> Option<Installation> {
    let id = session.actor;
    let at = world.agent_position(id);
    let fx = world.active_non_grid_fixtures()?;
    if session.site != fx.door || session.at.level != at.level {
        return None;
    }
    let b = world.active_non_grid_building()?;
    let floor = fx.floor(at.level)?;
    let f = *floor.fitting_at(session.at.point)?;
    let department = floor.fitting_department(fx.role, &f);
    let frame = Frame::storey(&b, 0., at.point);
    let here = |point| frame.point(planar(point));
    let cell = here(b.interior_point_mm(f.point));
    let (fit, approach, feet) = match (session.activity, f.kind) {
        (AtomicKind::WorkShift, Kind::Workstation) => {
            let job = world.agent_work_session(id)?;
            let fit = Fitted::machine(frame, f, department, Some(job.role))?;
            let controls = fit
                .model
                .controls?
                .map(|mm| Vec3::from_array(mm.map(f32::from)) * MM * fit.scale);
            let feet = fit.stance(controls);
            (fit, feet, feet)
        }
        (
            AtomicKind::WashHands
            | AtomicKind::WashGarment
            | AtomicKind::BrushTeeth
            | AtomicKind::DrinkWater,
            Kind::Vanity,
        )
        | (AtomicKind::TakeShower, Kind::Shower)
        | (AtomicKind::Kitchen(MealTask::Collect(_)), Kind::Fridge)
        | (AtomicKind::Kitchen(MealTask::Cook(_)), Kind::Stove) => {
            let side = floor.working_side(&b, f.point)?;
            (
                Fitted::at(frame, f, department, false),
                here(side.approach),
                here(side.standing),
            )
        }
        _ => return None,
    };
    Some(Installation {
        fit,
        cell,
        approach,
        stance: Some(feet),
    })
}
