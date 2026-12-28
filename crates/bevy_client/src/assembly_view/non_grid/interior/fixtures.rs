//! Detailed models are built around the structural envelope of the fitting.
//! The grid point marks the standing position in front of it.
use super::*;
use worldgen::regional::{NonGridFixtureKind, town_interior::FixturePlacement};

pub(super) fn emit(
    batch: &mut Batch,
    frame: Frame,
    anchor: FixturePlacement,
    role: NonGridBuildingRole,
    department: Option<worldgen::regional::town_interior::TownDepartment>,
    public: bool,
    finishes: &kit::Finishes,
) {
    if let Some(fitted) = kit::Fitted::at(frame, anchor, department, public) {
        fitted.emit(batch, finishes);
        return;
    }

    // Plumbed appliances retain the continuous tile, enamel and sheet
    // projections shared with their room's finish schedule.
    let frame = frame.aligned(anchor.bounds, anchor.quarter_turns);
    let [sx, sz] = anchor.model_scale(role);
    let scale = Vec3::new(sx, 1., sz);
    let offset = planar(anchor.model_offset_mm(role));
    let oak = color([0.56, 0.39, 0.24], 1.0);
    let walnut = color([0.38, 0.25, 0.16], 1.0);
    let porcelain = color([0.93, 0.93, 0.91], 1.0);
    let steel = color([0.72, 0.75, 0.78], 1.0);
    let dark_iron = color([0.22, 0.24, 0.27], 1.0);
    let linen = color([0.92, 0.90, 0.85], 1.0);
    let part = |batch: &mut Batch, local: Vec3, size: Vec3, tint: Tint, surf: Surface| {
        frame.block(batch, (local + offset) * scale, size * scale, tint, surf);
    };

    match anchor.kind {
        NonGridFixtureKind::Toilet => {
            part(
                batch,
                Vec3::new(0.0, 0.19, 0.08),
                Vec3::new(0.38, 0.38, 0.48),
                porcelain,
                Surface::ResidentialLimestone,
            );
            part(
                batch,
                Vec3::new(0.0, 0.40, 0.10),
                Vec3::new(0.42, 0.05, 0.46),
                linen,
                Surface::ResidentialLimestone,
            );
            part(
                batch,
                Vec3::new(0.0, 0.56, -0.22),
                Vec3::new(0.44, 0.48, 0.20),
                porcelain,
                Surface::ResidentialLimestone,
            );
            part(
                batch,
                Vec3::new(0.24, 0.72, -0.20),
                Vec3::new(0.08, 0.04, 0.04),
                steel,
                Surface::Sheet,
            );
        }
        NonGridFixtureKind::Shower => {
            part(
                batch,
                Vec3::new(0.0, 0.05, 0.0),
                Vec3::new(0.92, 0.10, 0.92),
                color([0.86, 0.88, 0.89], 1.0),
                Surface::KitchenQuarry,
            );
            part(
                batch,
                Vec3::new(0.0, 0.92, -0.42),
                Vec3::new(0.92, 1.72, 0.08),
                color([0.88, 0.91, 0.92], 1.0),
                Surface::ClinicalPlaster,
            );
            part(
                batch,
                Vec3::new(0.0, 1.15, -0.34),
                Vec3::new(0.05, 1.40, 0.05),
                steel,
                Surface::Sheet,
            );
            part(
                batch,
                Vec3::new(0.0, 1.82, -0.22),
                Vec3::new(0.22, 0.05, 0.26),
                steel,
                Surface::Sheet,
            );
            part(
                batch,
                Vec3::new(0.36, 1.02, -0.32),
                Vec3::new(0.18, 0.42, 0.06),
                color([0.42, 0.62, 0.70], 1.0),
                Surface::Felt,
            );
        }
        NonGridFixtureKind::Vanity => {
            part(
                batch,
                Vec3::new(0.0, 0.39, 0.0),
                Vec3::new(0.76, 0.78, 0.48),
                oak,
                Surface::Oak,
            );
            part(
                batch,
                Vec3::new(0.0, 0.81, 0.0),
                Vec3::new(0.82, 0.07, 0.52),
                porcelain,
                Surface::ResidentialLimestone,
            );
            part(
                batch,
                Vec3::new(0.0, 0.92, -0.14),
                Vec3::new(0.06, 0.18, 0.10),
                steel,
                Surface::Sheet,
            );
            part(
                batch,
                Vec3::new(0.0, 1.36, -0.20),
                Vec3::new(0.64, 0.66, 0.05),
                walnut,
                Surface::Oak,
            );
            part(
                batch,
                Vec3::new(0.0, 1.36, -0.17),
                Vec3::new(0.54, 0.56, 0.03),
                color([0.62, 0.72, 0.78], 1.0),
                Surface::Concrete,
            );
        }
        NonGridFixtureKind::Stove => {
            let body_surf = if matches!(
                role,
                NonGridBuildingRole::DinerCafe | NonGridBuildingRole::HotelLodging
            ) {
                Surface::Sheet
            } else {
                Surface::Concrete
            };
            let body_tint = if body_surf == Surface::Sheet {
                steel
            } else {
                color([0.30, 0.32, 0.35], 1.0)
            };
            part(
                batch,
                Vec3::new(0.0, 0.43, 0.0),
                Vec3::new(0.86, 0.86, 0.68),
                body_tint,
                body_surf,
            );
            part(
                batch,
                Vec3::new(0.0, 0.68, 0.35),
                Vec3::new(0.64, 0.05, 0.05),
                steel,
                Surface::Sheet,
            );
            for (bx, bz) in [(-0.20, -0.14), (0.20, -0.14), (-0.20, 0.14), (0.20, 0.14)] {
                part(
                    batch,
                    Vec3::new(bx, 0.88, bz),
                    Vec3::new(0.22, 0.03, 0.22),
                    dark_iron,
                    Surface::Concrete,
                );
            }
            part(
                batch,
                Vec3::new(-0.20, 0.96, 0.14),
                Vec3::new(0.24, 0.14, 0.24),
                color([0.74, 0.44, 0.26], 1.0),
                Surface::Sheet,
            );
            part(
                batch,
                Vec3::new(0.0, 1.04, -0.30),
                Vec3::new(0.86, 0.36, 0.08),
                color([0.84, 0.84, 0.80], 1.0),
                Surface::KitchenQuarry,
            );
        }
        NonGridFixtureKind::Fridge => {
            part(
                batch,
                Vec3::new(0.0, 0.86, 0.0),
                Vec3::new(0.72, 1.72, 0.66),
                color([0.89, 0.91, 0.92], 1.0),
                Surface::ClinicalPlaster,
            );
            part(
                batch,
                Vec3::new(0.0, 1.24, 0.335),
                Vec3::new(0.70, 0.025, 0.02),
                dark_iron,
                Surface::Sheet,
            );
            for hy in [0.90_f32, 1.46] {
                part(
                    batch,
                    Vec3::new(0.24, hy, 0.355),
                    Vec3::new(0.04, 0.28, 0.04),
                    steel,
                    Surface::Sheet,
                );
            }
        }
        _ => unreachable!("equipment is handled by the workshop kit"),
    }
}
