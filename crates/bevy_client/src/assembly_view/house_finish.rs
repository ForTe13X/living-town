//! Materials selected by the signed regional residential envelope.
use super::{
    Batch, BuildingPlan, FRAC_PI_2, RegionalFacade, RoofProfile, Surface, Vec3, color, compact,
    ground,
};
use crate::Sandbox;
use bevy::prelude::Quat;
use worldgen::{
    design::DesignSchool,
    regional::{ResidentialEnvelope, ResidentialRoofForm},
    storeys::FloorCellKind,
};

#[derive(Clone, Copy)]
pub(super) struct HouseFinish {
    envelope: ResidentialEnvelope,
    wall: Surface,
    paint: [f32; 3],
    trim: [f32; 3],
    accent: [f32; 3],
    roof: [f32; 3],
    cover: Surface,
}

impl HouseFinish {
    pub(super) fn for_world(world: &Sandbox, plan: &BuildingPlan) -> Option<Self> {
        let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        let envelope = region.residential_envelope(plan)?;
        Some(Self::from_envelope(envelope))
    }

    fn from_envelope(envelope: ResidentialEnvelope) -> Self {
        let role = usize::from(envelope.palette);
        let brick = match envelope.school {
            DesignSchool::ArtsAndCrafts => matches!(role, 0 | 3),
            DesignSchool::ArtDeco => matches!(role, 1 | 4),
            DesignSchool::Bauhaus => role == 2,
        };
        let boards = [
            [0.61, 0.73, 0.63],
            [0.88, 0.81, 0.67],
            [0.63, 0.72, 0.81],
            [0.74, 0.64, 0.52],
            [0.62, 0.69, 0.58],
            [0.84, 0.76, 0.69],
        ];
        let mortar_brick = [
            [0.86, 0.70, 0.56],
            [0.85, 0.68, 0.62],
            [0.82, 0.68, 0.58],
            [0.86, 0.67, 0.55],
            [0.80, 0.67, 0.60],
            [0.85, 0.73, 0.64],
        ];
        let (trim, accent) = match envelope.school {
            DesignSchool::ArtsAndCrafts => ([0.83, 0.76, 0.60], [0.31, 0.38, 0.28]),
            DesignSchool::ArtDeco => ([0.82, 0.79, 0.66], [0.28, 0.44, 0.42]),
            DesignSchool::Bauhaus => ([0.84, 0.84, 0.78], [0.40, 0.29, 0.25]),
        };
        let clay = envelope.roof == ResidentialRoofForm::Hip && matches!(role, 0 | 3);
        let shingles = [
            [0.47, 0.44, 0.39],
            [0.49, 0.42, 0.35],
            [0.42, 0.49, 0.52],
            [0.49, 0.40, 0.34],
            [0.40, 0.46, 0.40],
            [0.49, 0.51, 0.48],
        ];
        Self {
            envelope,
            wall: if brick {
                Surface::Brick
            } else {
                Surface::PaintedClapboard
            },
            paint: if brick {
                mortar_brick[role]
            } else {
                boards[role]
            },
            trim,
            accent,
            roof: if clay {
                [0.68, 0.42, 0.32]
            } else {
                shingles[role]
            },
            cover: if clay {
                Surface::RoofTile
            } else {
                Surface::CompositionShingles
            },
        }
    }

    pub(super) fn paint(self, facade: &mut RegionalFacade) {
        facade.finish = self.wall;
        facade.skin = self.paint;
        facade.frame = color(self.trim, 1.);
        facade.accent = color(self.accent, 1.);
        facade.school = Some(self.envelope.school);
    }

    pub(super) fn compact<'a>(
        self,
        roof: compact::Envelope<'a>,
        forward: [i32; 2],
    ) -> compact::Envelope<'a> {
        let form = match self.envelope.roof {
            ResidentialRoofForm::Hip => compact::RoofForm::Hip,
            ResidentialRoofForm::StreetGable => compact::RoofForm::StreetGable,
            ResidentialRoofForm::SideGable => compact::RoofForm::SideGable,
        };
        roof.with_residential_roof(
            forward,
            compact::ResidentialRoof {
                form,
                pitch: f32::from(self.envelope.rise_per_hundred) / 100.,
                cover: self.cover,
                tint: self.roof,
                trim: self.trim,
            },
        )
    }

    pub(super) fn finish_gable(self, roof: &mut RoofProfile<'_>) {
        roof.cover = self.cover;
        roof.roof_tint = self.roof;
    }

    /// A masonry or clapboard wall supports the brackets at the signed jambs.
    /// The projection only occupies air above the existing door approach.
    pub(super) fn hood(
        self,
        mesh: &mut Batch,
        plan: &BuildingPlan,
        origin: Vec3,
        street: usize,
    ) -> bool {
        let Some(floor) = plan
            .resolved_storeys
            .as_ref()
            .and_then(|storeys| storeys.floor(0))
        else {
            return false;
        };
        if floor.cell(plan.door) != Some(FloorCellKind::Door)
            || super::commercial_entry::supported_side(floor, plan.door) != Some(street)
        {
            return false;
        }
        let base = ground(plan.door) - origin + Vec3::Y * super::FLOOR;
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * street as f32);
        let at = |x, y, z| base + rotation * Vec3::new(x, y, z);
        let (half, front) = match self.envelope.school {
            DesignSchool::ArtsAndCrafts => (0.72, -1.13),
            DesignSchool::ArtDeco => (0.67, -1.05),
            DesignSchool::Bauhaus => (0.65, -1.02),
        };
        let (edge, rear, land) = (2.31, 2.50, -0.490);
        let deck = [
            at(half, edge, front),
            at(-half, edge, front),
            at(-half, rear, land),
            at(half, rear, land),
        ];
        let roof = color(self.accent, 0.76);
        let fascia = color(self.trim, 0.93);
        let bottom = deck.map(|p| p - Vec3::Y * 0.046);
        mesh.face([bottom[3], bottom[2], bottom[1], bottom[0]], fascia);
        for i in 0..4 {
            let j = (i + 1) % 4;
            mesh.face([bottom[i], bottom[j], deck[j], deck[i]], fascia);
        }
        mesh.surface_face(deck, roof, Surface::Sheet);
        mesh.oriented_box(
            at(0., edge - 0.018, front - 0.009),
            Vec3::new(2. * half, 0.075, 0.034),
            rotation,
            fascia,
        );
        mesh.oriented_box(
            at(0., rear + 0.017, -0.504),
            Vec3::new(2. * half + 0.054, 0.073, 0.039),
            rotation,
            roof,
        );
        for x in [-half + 0.106, half - 0.106] {
            let low = at(x, 2.12, -0.531);
            let high = at(x, edge - 0.025, front + 0.14);
            let axis = high - low;
            mesh.oriented_box(
                at(x, 2.243, -0.531),
                Vec3::new(0.09, 0.31, 0.054),
                rotation,
                fascia,
            );
            mesh.oriented_box(
                low.midpoint(high),
                Vec3::new(0.061, axis.length(), 0.063),
                Quat::from_rotation_arc(Vec3::Y, axis.normalize()) * rotation,
                fascia,
            );
        }
        true
    }
}
