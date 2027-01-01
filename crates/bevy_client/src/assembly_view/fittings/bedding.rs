//! Transform the measured support under an occupant into the frame of
//! their standing cell. Fixed and extending surfaces use the same solver.
use super::*;
use sandbox_world::{
    Sandbox, agents::AgentId, ai::affordances::AffordanceKind, routines::atomic::AtomicKind,
};
mod surface;
pub(super) use surface::Surface;

#[derive(Clone, Copy)]
enum Support {
    Roll,
    Carriage,
    Fixed { panel: Panel, access: Vec3 },
}

#[derive(Clone, Copy)]
pub(crate) struct BedMotion {
    pub contact: contact::BodyContact,
    pub phase: f32,
    support: Support,
}

/// A successful interrupt releases the claim immediately. Keep just the
/// fitted support and the unfinished part of the return stroke for the
/// local player. No service, clock, needs or inventory are restarted.
#[derive(Clone, Copy)]
pub(crate) struct GettingUp {
    pub motion: BedMotion,
    actor: AgentId,
    position: worldgen::storeys::StoreyPosition,
    pub(super) roll: Option<bedroll::Spread>,
    carriage: Option<sandbox_world::routines::FixtureUse>,
}

const TRANSFER_SECONDS: f32 = 1.84;

impl GettingUp {
    pub(crate) fn capture(exp: &crate::Expedition) -> Option<Self> {
        // A step immediately after an explicit stand continues that
        // motion rather than measuring the empty bed a second time.
        if let Some(exit) = Self::current(exp) {
            return Some(exit);
        }
        let world = &exp.world;
        let actor = world.active_protagonist_id();
        let motion = bed_motion(world, actor)?;
        if motion.phase <= 0. {
            return None;
        }
        Some(Self {
            motion,
            actor,
            position: world.agent_position(actor),
            roll: bedroll::Spread::for_actor(world, actor),
            carriage: matches!(motion.support, Support::Carriage)
                .then(|| world.agent_fixture_use(actor))
                .flatten(),
        })
    }

    pub(crate) fn current(exp: &crate::Expedition) -> Option<Self> {
        let exit = exp.getting_up?;
        let w = &exp.world;
        (w.active_protagonist_id() == exit.actor
            && w.agent_position(exit.actor) == exit.position
            && exit.motion.contact.current_floor(w)
            && w.agent_fixture_use(exit.actor).is_none()
            && w.agent_bedroll(exit.actor).is_none())
        .then_some(exit)
    }

    /// Grid beds can be several cells away from their access point.
    /// Keep the old fixture as a camera reference until the actor stands.
    pub(crate) fn bed_point(self) -> Option<worldgen::Point> {
        self.carriage.map(|bed| bed.at.point)
    }

    pub(crate) fn follow_step(mut self, exp: &mut crate::Expedition) -> f32 {
        self.position = exp.world.agent_position(self.actor);
        exp.getting_up = Some(self);
        self.motion.phase * TRANSFER_SECONDS
    }

    pub(crate) fn advance(exp: &mut crate::Expedition, dt: f32) {
        exp.getting_up = Self::current(exp).and_then(|mut exit| {
            exit.motion.phase -= dt / TRANSFER_SECONDS;
            (exit.motion.phase > 0.).then_some(exit)
        });
    }

    pub(super) fn carriage(
        exp: &crate::Expedition,
        site: worldgen::Point,
        at: worldgen::storeys::StoreyPosition,
    ) -> Option<(sandbox_world::routines::FixtureUse, f32)> {
        let user = exp.getting_up?.carriage?;
        if user.at != at || user.site != site {
            return None;
        }
        Some((user, Self::current(exp)?.motion.phase))
    }
}

pub(super) fn phase(ticks: u16, fraction: f32) -> f32 {
    let duration = f32::from(ticks.max(1)) * sandbox_world::WORLD_TICK.as_secs_f32();
    (fraction.min(1. - fraction) * duration / (duration * 0.34).min(TRANSFER_SECONDS)).clamp(0., 1.)
}

pub(crate) fn sleep_phase(world: &Sandbox, actor: AgentId) -> Option<f32> {
    let action = world.agent_routine(actor)?.active_atomic.as_ref()?;
    if action.kind != AtomicKind::Sleep {
        return None;
    }
    Some(phase(action.total_ticks, action.timing(world).fraction()))
}

pub(crate) fn bed_motion(world: &Sandbox, actor: AgentId) -> Option<BedMotion> {
    let phase = sleep_phase(world, actor)?;
    let support = if world.agent_bedroll(actor).is_some() {
        Support::Roll
    } else {
        let (user, ad) = world.agent_fixture_binding(actor)?;
        if user.service != AffordanceKind::Bed {
            return None;
        }
        if world.active_non_grid_fixtures().is_some() {
            let (contact, fit, access) =
                crate::assembly_view::non_grid::interior::town_body(world, actor)?;
            return BedMotion::installed(contact, fit, access, phase);
        }
        ad.standing()?;
        Support::Carriage
    };
    let contact = contact::body_contact_for(world, actor).filter(|s| s.sleep)?;
    Some(BedMotion {
        contact,
        phase,
        support,
    })
}

type Panel = (Model, Vec3);

impl Support {
    /// Position relative to the user's cell, in the local +Z direction.
    fn panels(self, phase: f32) -> (Panel, Option<Panel>) {
        match self {
            Self::Fixed { panel, .. } => (panel, None),
            Self::Roll => ((Model::Bedroll, bedroll::CENTRE), None),
            Self::Carriage => (
                (Model::Daybed, -Vec3::Z),
                Some((Model::BedLeaf, trundle::extension(phase) - Vec3::Z)),
            ),
        }
    }

    /// Cache one longitudinal survey per authored support. Placements
    /// apply their own translation, including the moving foot panel.
    fn quilt(self) -> (std::sync::Arc<Surface>, Vec3) {
        let (base, extra) = self.panels(1.);
        let (piece, origin) = extra.unwrap_or(base);
        (Surface::get(piece), origin)
    }
}

impl BedMotion {
    pub(crate) fn standing_height(self) -> f32 {
        if matches!(self.support, Support::Roll) {
            self.contact.offset.y
        } else {
            0.
        }
    }

    pub(crate) fn quilt_height(self, depth: f32) -> f32 {
        let (m, origin) = self.support.quilt();
        let index = ((depth - origin.z - m.rear) / MM).round() as usize;
        origin.y + m.quilt[index.min(m.quilt.len() - 1)]
    }

    pub(crate) fn pillow(self) -> (Vec3, f32) {
        let ((head, origin), _) = self.support.panels(1.);
        let pads = &library().pieces[&head].pads;
        let [a, b] = [0, 1].map(|i| pads[i].center() + origin);
        ((a + b) * 0.5, (b.y - a.y) / (b.z - a.z))
    }

    pub(crate) fn ankle_limit(self) -> f32 {
        let (top, origin) = self.support.quilt();
        origin.z + top.front - 0.125
    }

    /// Resolve the open edge from the accepted access point. Keep the
    /// turn near the foot of the bed so a raised side rail or an occupied
    /// bedside table does not sit between the person and the mattress.
    pub(crate) fn entry(self) -> Option<(Vec3, f32, f32)> {
        let Support::Fixed {
            panel: (piece, origin),
            access,
        } = self.support
        else {
            return None;
        };
        let toward = access - origin;
        let panel = &library().pieces[&piece];
        let half = f32::from(panel.footprint[1]) * MM * 0.5;
        let end = self.ankle_limit() + 0.125;
        let (local, yaw) = if toward.z > half {
            let center = self.pillow().0.x;
            (Vec3::new(center, 0., end - 0.067), 0.)
        } else {
            let side = toward.x.signum();
            let edge = self.support.quilt().0.side[usize::from(side > 0.)];
            (
                Vec3::new(origin.x + edge - side * 0.16, 0., end - 0.43),
                side * std::f32::consts::FRAC_PI_2,
            )
        };
        let boundary = if yaw == 0. {
            origin.z + half
        } else {
            origin.x * toward.x.signum() + 0.5 * f32::from(panel.footprint[0]) * MM
        };
        Some((
            Quat::from_rotation_y(self.contact.yaw) * local,
            yaw,
            boundary,
        ))
    }

    fn installed(
        contact: contact::BodyContact,
        fit: Fitted,
        access: Vec3,
        phase: f32,
    ) -> Option<Self> {
        if !contact.sleep || fit.scale != Vec3::ONE || fit.model.pads.len() != 2 {
            return None;
        }
        let to_local = Quat::from_rotation_y(-contact.yaw);
        let support = Support::Fixed {
            panel: (fit.model.name, to_local * fit.frame.origin),
            access: to_local * access,
        };
        Some(Self {
            contact,
            phase,
            support,
        })
    }

    pub(crate) fn mesh_top(self, p: Vec3) -> Option<f32> {
        let here = Quat::from_rotation_y(-self.contact.yaw) * p;
        let (head, extension) = self.support.panels(self.phase);
        let mut top: Option<f32> = None;
        for (piece, offset) in std::iter::once(head).chain(extension) {
            let mesh = &library().pieces[&piece];
            if let Some(local) = Surface::get(piece).height(mesh, here - offset) {
                let y = offset.y + local;
                top = Some(top.map_or(y, |old| old.max(y)));
            }
        }
        top
    }

    #[cfg(test)]
    pub(crate) fn rear_limit(self) -> f32 {
        match self.support {
            Support::Carriage => -1.365, // inside face of the headboard
            Support::Roll | Support::Fixed { .. } => {
                let (surface, origin) = self.support.quilt();
                origin.z + surface.rear
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn cabinet_clearance() -> f32 {
        let cabinet = trundle::bridge(0);
        cabinet
            .model
            .vertices
            .iter()
            .map(|v| cabinet.frame.point(v.xyz).y)
            .fold(f32::INFINITY, f32::min)
    }

    /// Exercise every installed sleeping model at both sides and the
    /// foot, including the nearest legal walk clearance and oblique lots.
    #[cfg(test)]
    pub(crate) fn installed_samples() -> impl Iterator<Item = Self> {
        library()
            .pieces
            .iter()
            .filter(|(piece, model)| {
                !matches!(piece, Model::Daybed | Model::BedLeaf | Model::Bedroll)
                    && matches!(
                        model.contact,
                        Some(models::Contact(models::Purpose::Sleep, ..))
                    )
            })
            .flat_map(|(_, model)| {
                let [w, d] = model.footprint.map(|mm| 0.5 * f32::from(mm) * MM);
                let gap = worldgen::regional::town_interior::WALK_CLEARANCE_MM as f32 * MM;
                [
                    (0., d + 0.33),
                    (-w - 0.33, 0.),
                    (-w - gap, -0.75 * d),
                    (-w - gap, 0.7 * d),
                    (w + gap, -0.7 * d),
                    (w + gap, 0.7 * d),
                    (-0.7 * w, d + gap),
                    (0.7 * w, d + gap),
                ]
                .into_iter()
                .enumerate()
                .map(move |(index, (x, z))| {
                    let rot = Quat::from_rotation_y(0.977 * index as f32);
                    let frame = Frame {
                        origin: rot * Vec3::new(-x, 0., -z),
                        rot,
                    };
                    let fit = Fitted {
                        frame,
                        scale: Vec3::ONE,
                        model: model.clone(),
                    };
                    let contact = fit.contact(contact::Site::Town(0), 1).unwrap();
                    Self::installed(contact, fit, Vec3::ZERO, 1.).unwrap()
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[cfg(test)]
    pub(crate) fn sample(approach: worldgen::Point, phase: f32, roll: bool) -> Self {
        use worldgen::Point;
        let at = Point::new(0, 0);
        let (fit, support) = if roll {
            (bedroll::fitted(at, approach), Support::Roll)
        } else {
            let mut fit = trundle::head(at, approach);
            fit.frame.origin = run::delta(approach, at);
            (fit, Support::Carriage)
        };
        let contact = fit.contact(contact::Site::Grid(at), 1).unwrap();
        Self {
            contact,
            phase,
            support,
        }
    }
}
