//! Fitted equipment is a rigid, local assembly. The plan supplies the
//! footprint and facing. Occupants and prices always remain in Sandbox.
mod models;
use super::*;
use crate::assembly_view::mix_color;
use models::{Model, Template, library};
use worldgen::{
    NonGridFixtureKind as Kind,
    regional::town_interior::{FixturePlacement, TownDepartment as D},
};

/// Apply the site's finish schedule to the authored material slots.
/// Hardware, paper, screens and safety markings retain their purpose.
pub(super) struct Finishes {
    colors: Vec<Tint>,
}

impl Finishes {
    pub(super) fn new(b: &NonGridBuilding) -> Self {
        let style = genre_style(b);
        Self::styled(
            style.trim_rgb,
            style.accent_rgb,
            style.wall_rgb,
            b.identity.genre,
        )
    }

    pub(super) fn styled(
        trim: [f32; 3],
        accent: [f32; 3],
        wall: [f32; 3],
        genre: ArchitecturalGenre,
    ) -> Self {
        use ArchitecturalGenre::*;
        let light = matches!(
            genre,
            NordicTimberBrick | JapaneseMinimalConcrete | MassTimberContemporary
        );
        let dark = matches!(genre, ArtsAndCrafts | MachiyaTimber | IndustrialHeritage);
        let colors = library()
            .swatches
            .iter()
            .map(|(name, base)| match name.as_str() {
                "timber" if light => mix_color(*base, [0.87, 0.71, 0.50], 0.65),
                "timber" if dark => mix_color(*base, trim, 0.4),
                "stain" => mix_color(*base, trim, 0.46),
                "coat" => mix_color(*base, accent, 0.70),
                "band" if genre == ArtDeco => color([0.84, 0.65, 0.32], 1.),
                "band" => mix_color(*base, trim, 0.36),
                "wool" => mix_color(*base, accent, 0.68),
                "ivory" => mix_color(*base, wall, 0.26),
                _ => color(*base, 1.),
            })
            .collect();
        Self { colors }
    }
}

fn select(f: FixturePlacement, d: Option<D>, public: bool) -> Option<Model> {
    use Kind::*;
    Some(match (f.kind, d) {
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
        (Toilet | Vanity | Stove | Fridge | Shower, _) => return None,
    })
}

#[derive(Clone, Copy)]
pub(super) struct Fitted {
    pub frame: Frame,
    pub scale: Vec3,
    model: &'static Template,
}

impl Fitted {
    pub(super) fn at(
        frame: Frame,
        f: FixturePlacement,
        d: Option<D>,
        public: bool,
    ) -> Option<Self> {
        let model = &library().pieces[&select(f, d, public)?];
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
        Some(Self {
            frame: frame.aligned(f.bounds, f.quarter_turns),
            scale,
            model,
        })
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
            model,
        }
    }

    /// Bottom left, bottom right, top right, top left as seen from the audience.
    pub(super) fn aperture(self) -> [Vec3; 4] {
        let [w, lo, hi, z] = self
            .model
            .picture
            .expect("projection aperture")
            .map(|v| f32::from(v) * MM);
        [[-w, lo], [w, lo], [w, hi], [-w, hi]]
            .map(|[x, y]| self.frame.point(self.scale * Vec3::new(x, y, z)))
    }

    pub(super) fn trays(self) -> &'static [models::Tray] {
        &self.model.trays
    }

    pub(super) fn emit(self, batch: &mut Batch, finishes: &Finishes) {
        let base = batch.positions.len() as u32;
        let normal_scale = self.scale.recip();
        batch.positions.reserve(self.model.vertices.len());
        batch.normals.reserve(self.model.vertices.len());
        batch.colors.reserve(self.model.vertices.len());
        for v in &self.model.vertices {
            batch
                .positions
                .push(self.frame.point(self.scale * v.xyz).to_array());
            let normal = self.frame.rot * (normal_scale * v.normal).normalize();
            batch.normals.push(normal.to_array());
            batch
                .colors
                .push(mul_tint(finishes.colors[v.finish], v.exposure));
        }
        batch
            .indices
            .extend(self.model.indices.iter().map(|&n| base + u32::from(n)));
    }
}

/// Body contact relative to the standing tile and finished floor. Use the
/// same local transform as the fitting to avoid precision loss on rebase.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TownContact {
    pub offset: Vec3,
    pub yaw: f32,
    pub sleep: bool,
    /// Centre of the picture relative to the standing tile, if assigned.
    pub picture: Option<(Point, Vec3)>,
    pub address: u64,
    pub level: i8,
}

impl TownContact {
    pub fn horizontal(self) -> Vec3 {
        self.offset.with_y(0.)
    }
    pub fn watching(self) -> Option<(f32, f32)> {
        let d = Quat::from_rotation_y(-self.yaw)
            * (self.picture?.1 - self.horizontal() - Vec3::Y * 1.28);
        let yaw = d.x.atan2(d.z).clamp(-0.72, 0.72);
        let pitch = -d.y.atan2(d.x.hypot(d.z)).clamp(-0.22, 0.45);
        Some((yaw, pitch))
    }

    pub fn hips_y(self) -> f32 {
        self.offset.y + if self.sleep { 0.113 } else { 0.095 }
    }
    pub fn current_floor(self, world: &Sandbox) -> bool {
        self.level == world.player_level()
            && world
                .active_non_grid_building()
                .is_some_and(|b| b.id == self.address)
    }
}

impl Fitted {
    pub(super) fn contact(self, address: u64, level: i8) -> Option<TownContact> {
        let models::Contact(purpose, x, y, z, turns) = self.model.contact?;
        let local = Vec3::new(f32::from(x), f32::from(y), f32::from(z)) * MM;
        let forward =
            self.frame.rot * Quat::from_rotation_y(f32::from(turns) * FRAC_PI_2) * Vec3::Z;
        Some(TownContact {
            offset: self.frame.point(self.scale * local),
            yaw: forward.x.atan2(forward.z),
            sleep: purpose == models::Purpose::Sleep,
            picture: None,
            address,
            level,
        })
    }
}

pub(crate) fn town_contact(world: &Sandbox) -> Option<TownContact> {
    use sandbox_world::PlayerFixtureActionKind as Action;
    let fx = world.active_non_grid_fixtures()?;
    let b = world.active_non_grid_building()?;
    let (at, sleep) = if let Some(rest) = world.player_bed_rest() {
        (rest.head, true)
    } else {
        if !matches!(
            world.player_active_fixture_action()?,
            Action::DinerSeat | Action::EntertainmentSeat
        ) {
            return None;
        }
        let claim = world
            .agent_routine(world.active_protagonist_id())?
            .claimed_affordance?;
        let ad = world.ai_affordances().get(claim)?;
        if ad.building != fx.door {
            return None;
        }
        (ad.at, false)
    };
    let p = world.player();
    if at.level != world.player_level() || (at.point != p && !fx.allows_step(at.level, p, at.point))
    {
        return None;
    }
    let floor = fx.floor(at.level)?;
    let f = *floor.fitting_at(at.point)?;
    let frame = Frame::storey(&b, 0., p);
    let fit = Fitted::at(frame, f, floor.fitting_department(fx.role, &f), false)?;
    let mut contact = fit
        .contact(b.id, at.level)
        .filter(|contact| contact.sleep == sleep)?;
    if let Some(panel) = floor.screen_at(at.point) {
        let [left, _, right, _] = Fitted::projection(frame, panel).aperture();
        contact.picture = Some((at.point, left.lerp(right, 0.5)));
    }
    Some(contact)
}
