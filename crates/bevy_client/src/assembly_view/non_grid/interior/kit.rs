//! Fitted equipment is a rigid, local assembly. The plan supplies the
//! footprint and facing. Occupants and prices always remain in Sandbox.
mod operator;
use super::*;
use crate::assembly_view::fittings::contact::{BodyContact, Site};
use crate::assembly_view::fittings::models::{Model, library};
pub(super) use crate::assembly_view::fittings::{Finishes, Fitted};
pub(in crate::assembly_view) use operator::town_installation;
use worldgen::{
    NonGridFixtureKind as Kind,
    regional::town_interior::{FixturePlacement, TownDepartment as D},
};

impl Finishes {
    pub(in crate::assembly_view) fn new(b: &NonGridBuilding) -> Self {
        let style = genre_style(b);
        Self::styled(
            style.trim_rgb,
            style.accent_rgb,
            style.wall_rgb,
            b.identity.genre,
        )
    }
}

fn select(f: FixturePlacement, d: Option<D>, public: bool) -> Model {
    use Kind::*;
    match (f.kind, d) {
        (RetailShelf, _) if !public => Model::Pallet,
        (RetailShelf, Some(D::Dispensary)) => Model::Dispensary,
        (RetailShelf, _) => Model::Market,
        (Workstation, Some(D::Workshop)) => Model::Press,
        (Workstation, Some(D::FrontDesk)) => Model::Reception,
        (Workstation, Some(D::Market | D::Receiving | D::Foyer)) => Model::Checkout,
        (Workstation, Some(D::Nursing | D::Examination | D::Ward | D::Dispensary)) => Model::Nurse,
        (Workstation, Some(D::Kitchen)) => Model::Prep,
        (Workstation, Some(D::Taproom | D::Counter)) => Model::Tap,
        (Workstation, _) => Model::Office,
        (Bed, Some(D::Examination | D::Ward)) => Model::Trolley,
        (Bed, _) if f.compact => Model::Single,
        (Bed, _) => Model::Double,
        (EntertainmentSeat, Some(D::Examination | D::Ward | D::Nursing | D::Dispensary)) => {
            Model::Waiting
        }
        (EntertainmentSeat, _) => Model::Club,
        (StageSeat, Some(D::Auditorium)) => Model::Cinema,
        (StageSeat, _) => Model::Waiting,
        (BookshopShelf, _) => Model::Archive,
        (ArcadeCabinet, _) => Model::Arcade,
        (DiningSeat, _) => Model::Dining,
        (Toilet, _) => Model::Closet,
        (Shower, _) => Model::Rain,
        (Vanity, _) => Model::Basin,
        (Stove, _) => Model::Cooker,
        (Fridge, _) => Model::Icebox,
    }
}

impl Fitted {
    pub(super) fn at(frame: Frame, f: FixturePlacement, d: Option<D>, public: bool) -> Self {
        Self::place(frame, f, select(f, d, public))
    }

    pub(super) fn installed(
        frame: Frame,
        f: FixturePlacement,
        floor: &TownFloor,
        role: NonGridBuildingRole,
        public: bool,
        tenant: Option<sandbox_world::economy::FacilityRole>,
    ) -> Self {
        let department = floor.fitting_department(role, &f);
        Self::handling(frame, f, floor.bench_use(f.point))
            .or_else(|| Self::machine(frame, f, department, tenant))
            .unwrap_or_else(|| Self::at(frame, f, department, public))
    }

    pub(super) fn handling(
        frame: Frame,
        f: FixturePlacement,
        usage: Option<worldgen::regional::town_interior::BenchUse>,
    ) -> Option<Self> {
        use worldgen::regional::town_interior::BenchUse;
        if f.kind != Kind::Workstation {
            return None;
        }
        let name = match usage? {
            BenchUse::Intake => Model::Intake,
            BenchUse::Packing => Model::Packing,
            BenchUse::Processing => return None,
        };
        Some(Self::place(frame, f, name))
    }

    pub(super) fn machine(
        frame: Frame,
        f: FixturePlacement,
        dept: Option<D>,
        tenant: Option<sandbox_world::economy::FacilityRole>,
    ) -> Option<Self> {
        use sandbox_world::economy::FacilityRole as F;
        if f.kind != Kind::Workstation || dept != Some(D::Workshop) {
            return None;
        }
        let name = match tenant? {
            F::Mill => Model::Mill,
            F::Bakery => Model::Baker,
            F::Factory => Model::Lathe,
            F::TextileApparelWorks => Model::Loom,
            F::Dairy => Model::Dairy,
            F::SoapPaperWorks => Model::Soap,
            F::UtilityPlant => Model::Relay,
            F::SanitationDepot => Model::Wash,
            _ => return None,
        };
        let mut fit = Self::place(frame, f, name);
        // Uniform scale preserves round bores, shafts and bearing clearances.
        fit.scale = Vec3::splat(fit.scale.min_element());
        // Put a smaller machine on a raised base in a narrow bay.
        // Keep the controls at the nominal working height.
        fit.frame.origin.y += fit.base_height();
        Some(fit)
    }

    fn base_height(&self) -> f32 {
        (1. - self.scale.x) * 1.24
    }

    fn place(frame: Frame, f: FixturePlacement, name: Model) -> Self {
        let model = &library().pieces[&name];
        let [w, h] = model.footprint.map(f32::from);
        let mut size = f.bounds.size();
        if f.quarter_turns % 2 == 1 {
            size.swap(0, 1);
        }
        // Preserve proportions for narrow task chairs in a larger lounge
        // bay. Compact furniture may shrink to its surveyed clearance.
        let scale = Vec3::new(
            (size[0] as f32 / w).min(1.),
            1.,
            (size[1] as f32 / h).min(1.),
        );
        Self {
            frame: frame.aligned(f.bounds, f.quarter_turns),
            scale,
            model: model.clone(),
        }
    }

    /// A single copy of each moving assembly, centred on the axle in
    /// drawing space. All the corresponding workstations share this mesh.
    pub(super) fn spindle(&self) -> Option<(Transform, Vec3, i16)> {
        let drive = self.model.drive?;
        let pivot = Vec3::from_array(drive.pivot.map(|a| f32::from(a) * MM));
        Some((
            Transform::from_translation(self.frame.point(self.scale * pivot))
                .with_rotation(self.frame.rot)
                .with_scale(self.scale),
            [Vec3::X, Vec3::Y, Vec3::Z][drive.axis],
            drive.rpm,
        ))
    }

    pub(super) fn rotor(&self, finishes: &Finishes) -> Mesh {
        let drive = self.model.drive.expect("moving equipment");
        let pivot = Vec3::from_array(drive.pivot.map(|a| f32::from(a) * MM));
        let mut moving = Batch::default();
        for v in &self.model.vertices[drive.split.vertex..] {
            moving.positions.push((v.xyz - pivot).to_array());
            moving.normals.push(v.normal.to_array());
            moving
                .colors
                .push(mul_tint(finishes.colors[v.finish], v.exposure));
        }
        moving.indices.extend(
            self.model.indices[drive.split.triangle * 3..]
                .iter()
                .map(|&i| u32::from(i) - drive.split.vertex as u32),
        );
        moving.into_mesh()
    }

    pub(super) fn projection(
        frame: Frame,
        panel: worldgen::regional::town_interior::Screen,
    ) -> Self {
        let model = &library().pieces[&Model::Projection];
        let mut frame = frame.aligned(panel.bounds, panel.quarter_turns);
        frame.origin.y += panel.bottom_mm as f32 * MM;
        Self {
            frame,
            scale: Vec3::new(
                panel.width_mm() as f32 / f32::from(model.footprint[0]),
                (panel.top_mm - panel.bottom_mm) as f32 * MM,
                1.,
            ),
            model: model.clone(),
        }
    }

    /// Bottom left, bottom right, top right, top left as seen from the audience.
    pub(super) fn aperture(&self) -> [Vec3; 4] {
        let [w, lo, hi, z] = self
            .model
            .picture
            .expect("projection aperture")
            .map(|v| f32::from(v) * MM);
        [[-w, lo], [w, lo], [w, hi], [-w, hi]]
            .map(|[x, y]| self.frame.point(self.scale * Vec3::new(x, y, z)))
    }
}

impl Mounted {
    pub(super) fn emit_mounted(&self, batch: &mut Batch, finishes: &Finishes) {
        let fit = &self.fit;
        let lift = fit.base_height();
        if fit.model.controls.is_some() && lift > 0.001 {
            fit.frame.block(
                batch,
                Vec3::NEG_Y * (0.5 * lift),
                Vec3::new(1.25 * fit.scale.x, lift, 0.69 * fit.scale.z),
                color([0.28, 0.31, 0.31], 1.),
                Surface::Concrete,
            );
        }
        self.emit(batch, finishes);
    }
}

pub(crate) fn town_contact_for(
    world: &Sandbox,
    id: sandbox_world::agents::AgentId,
) -> Option<BodyContact> {
    town_body(world, id).map(|(body, _, _)| body)
}

/// Resolve one installation in the actor's frame. A working side can be
/// distinct from the service cell, including across a rotated floor.
pub(in crate::assembly_view) fn town_body(
    world: &Sandbox,
    id: sandbox_world::agents::AgentId,
) -> Option<(BodyContact, Fitted, Vec3)> {
    use sandbox_world::PlayerFixtureActionKind as Action;
    let fx = world.active_non_grid_fixtures()?;
    let b = world.active_non_grid_building()?;
    let player = id == world.active_protagonist_id();
    let (at, sleep) =
        if let sandbox_world::PlayerActivity::BedRest(rest) = world.actor_activity_of(id) {
            (rest.head, true)
        } else {
            if player
                && !matches!(
                    world.player_active_fixture_action()?,
                    Action::DiningChair
                        | Action::DinerSeat
                        | Action::EntertainmentSeat
                        | Action::Toilet
                )
            {
                return None;
            }
            let session = world.agent_fixture_use(id)?;
            if session.site != fx.door {
                return None;
            }
            (
                session.at,
                session.activity == sandbox_world::routines::atomic::AtomicKind::Sleep,
            )
        };
    let actor = world.agent_position(id);
    let p = actor.point;
    if at.level != actor.level || (at.point != p && !fx.allows_step(at.level, p, at.point)) {
        return None;
    }
    let floor = fx.floor(at.level)?;
    let f = *floor.fitting_at(at.point)?;
    let frame = Frame::storey(&b, 0., p);
    let fit = Fitted::at(frame, f, floor.fitting_department(fx.role, &f), false);
    let mut contact = fit
        .contact(Site::Town(b.id), at.level)
        .filter(|contact| contact.sleep == sleep)?;
    if let Some(panel) = floor.screen_at(at.point) {
        let [left, _, right, _] = Fitted::projection(frame, panel).aperture();
        contact.picture = Some((at.point, left.lerp(right, 0.5)));
    }
    let access = frame.point(planar(b.interior_point_mm(at.point)));
    Some((contact, fit, access))
}
