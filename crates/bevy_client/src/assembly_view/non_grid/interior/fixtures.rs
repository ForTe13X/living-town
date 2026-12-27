//! Detailed models are built around the structural envelope of the fitting.
//! The grid point marks the standing position in front of it.
use super::*;
use worldgen::regional::{NonGridFixtureKind, town_interior::FixturePlacement};

pub(super) fn emit(
    batch: &mut Batch,
    frame: Frame,
    anchor: FixturePlacement,
    role: NonGridBuildingRole,
    style_hash: u64,
) {
    let frame = frame.aligned(anchor.bounds, anchor.quarter_turns);
    let [sx, sz] = anchor.model_scale(role);
    let scale = Vec3::new(sx, 1., sz);
    let offset = planar(anchor.model_offset_mm(role));
    let oak = color([0.56, 0.39, 0.24], 1.0);
    let walnut = color([0.38, 0.25, 0.16], 1.0);
    let pine = color([0.74, 0.60, 0.42], 1.0);
    let porcelain = color([0.93, 0.93, 0.91], 1.0);
    let steel = color([0.72, 0.75, 0.78], 1.0);
    let dark_iron = color([0.22, 0.24, 0.27], 1.0);
    let linen = color([0.92, 0.90, 0.85], 1.0);
    let brass = color([0.80, 0.65, 0.30], 1.0);
    let h = style_hash
        ^ ((anchor.point.x as u64).wrapping_mul(0x9e37_79b9))
        ^ ((anchor.point.y as u64).wrapping_mul(0x85eb_ca6b));
    let bedding_palette = [
        color([0.28, 0.44, 0.56], 1.0),
        color([0.62, 0.34, 0.28], 1.0),
        color([0.32, 0.48, 0.38], 1.0),
        color([0.54, 0.44, 0.30], 1.0),
    ];
    let blanket = bedding_palette[(h as usize) % bedding_palette.len()];
    let goods_palette = [
        color([0.74, 0.30, 0.24], 1.0),
        color([0.30, 0.54, 0.34], 1.0),
        color([0.82, 0.66, 0.28], 1.0),
        color([0.26, 0.42, 0.62], 1.0),
        color([0.78, 0.52, 0.30], 1.0),
    ];

    let part = |batch: &mut Batch, local: Vec3, size: Vec3, tint: Tint, surf: Surface| {
        frame.block(batch, (local + offset) * scale, size * scale, tint, surf);
    };

    match anchor.kind {
        NonGridFixtureKind::Bed => {
            if role == NonGridBuildingRole::ClinicApothecary {
                part(
                    batch,
                    Vec3::new(0.0, 0.24, 0.0),
                    Vec3::new(1.02, 0.40, 1.88),
                    steel,
                    Surface::Sheet,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.50, 0.0),
                    Vec3::new(0.96, 0.16, 1.80),
                    color([0.92, 0.94, 0.93], 1.0),
                    Surface::ClinicalSheet,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.60, 0.34),
                    Vec3::new(0.92, 0.08, 0.92),
                    color([0.54, 0.72, 0.68], 1.0),
                    Surface::Felt,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.62, -0.66),
                    Vec3::new(0.68, 0.12, 0.34),
                    linen,
                    Surface::Felt,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.56, -0.92),
                    Vec3::new(1.04, 0.76, 0.07),
                    steel,
                    Surface::Sheet,
                );
            } else {
                part(
                    batch,
                    Vec3::new(0.0, 0.20, 0.0),
                    Vec3::new(1.24, 0.34, 1.82),
                    oak,
                    Surface::Oak,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.44, 0.0),
                    Vec3::new(1.16, 0.18, 1.74),
                    linen,
                    Surface::Felt,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.50, 0.26),
                    Vec3::new(1.18, 0.12, 1.12),
                    blanket,
                    Surface::Felt,
                );
                for px in [-0.28_f32, 0.28] {
                    part(
                        batch,
                        Vec3::new(px, 0.58, -0.60),
                        Vec3::new(0.46, 0.12, 0.32),
                        linen,
                        Surface::Felt,
                    );
                }
                part(
                    batch,
                    Vec3::new(0.0, 0.52, -0.88),
                    Vec3::new(1.28, 0.88, 0.09),
                    walnut,
                    Surface::Oak,
                );
                if !anchor.compact {
                    part(
                        batch,
                        Vec3::new(0.84, 0.26, -0.62),
                        Vec3::new(0.38, 0.52, 0.38),
                        oak,
                        Surface::Oak,
                    );
                    part(
                        batch,
                        Vec3::new(0.84, 0.64, -0.62),
                        Vec3::new(0.18, 0.22, 0.18),
                        brass,
                        Surface::Felt,
                    );
                }
            }
        }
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
        NonGridFixtureKind::DiningSeat => {
            // Table + paired cushioned timber dining chair.
            part(
                batch,
                Vec3::new(0.0, 0.74, 0.0),
                Vec3::new(0.84, 0.06, 0.74),
                oak,
                Surface::Oak,
            );
            for (lx, lz) in [(-0.34, -0.28), (0.34, -0.28), (-0.34, 0.28), (0.34, 0.28)] {
                part(
                    batch,
                    Vec3::new(lx, 0.36, lz),
                    Vec3::new(0.07, 0.72, 0.07),
                    walnut,
                    Surface::Oak,
                );
            }
            part(
                batch,
                Vec3::new(-0.14, 0.79, 0.0),
                Vec3::new(0.24, 0.03, 0.24),
                porcelain,
                Surface::ResidentialLimestone,
            );
            part(
                batch,
                Vec3::new(0.18, 0.81, -0.06),
                Vec3::new(0.09, 0.10, 0.09),
                color([0.30, 0.48, 0.54], 1.0),
                Surface::ResidentialLimestone,
            );
            part(
                batch,
                Vec3::new(0.0, 0.44, 0.48),
                Vec3::new(0.42, 0.07, 0.40),
                blanket,
                Surface::CinemaCloth,
            );
            part(
                batch,
                Vec3::new(0.0, 0.72, 0.66),
                Vec3::new(0.42, 0.50, 0.06),
                oak,
                Surface::Oak,
            );
            for (cx, cz) in [(-0.17, 0.32), (0.17, 0.32), (-0.17, 0.64), (0.17, 0.64)] {
                part(
                    batch,
                    Vec3::new(cx, 0.22, cz),
                    Vec3::new(0.055, 0.44, 0.055),
                    walnut,
                    Surface::Oak,
                );
            }
        }
        NonGridFixtureKind::Workstation => {
            if role == NonGridBuildingRole::WorkshopIndustrial {
                part(
                    batch,
                    Vec3::new(0.0, 0.84, 0.0),
                    Vec3::new(1.24, 0.09, 0.66),
                    pine,
                    Surface::Oak,
                );
                for (lx, lz) in [(-0.54, -0.26), (0.54, -0.26), (-0.54, 0.26), (0.54, 0.26)] {
                    part(
                        batch,
                        Vec3::new(lx, 0.40, lz),
                        Vec3::new(0.08, 0.80, 0.08),
                        dark_iron,
                        Surface::Sheet,
                    );
                }
                part(
                    batch,
                    Vec3::new(-0.34, 0.98, 0.08),
                    Vec3::new(0.32, 0.18, 0.20),
                    color([0.68, 0.24, 0.20], 1.0),
                    Surface::Sheet,
                );
                part(
                    batch,
                    Vec3::new(0.36, 0.95, -0.06),
                    Vec3::new(0.20, 0.14, 0.24),
                    steel,
                    Surface::Sheet,
                );
            } else {
                // Polished service / checkout / office desk with register/monitor.
                part(
                    batch,
                    Vec3::new(0.0, 0.45, 0.0),
                    Vec3::new(1.18, 0.90, 0.56),
                    oak,
                    Surface::Oak,
                );
                part(
                    batch,
                    Vec3::new(0.0, 0.93, 0.0),
                    Vec3::new(1.24, 0.07, 0.62),
                    porcelain,
                    Surface::ResidentialLimestone,
                );
                part(
                    batch,
                    Vec3::new(-0.22, 1.12, -0.04),
                    Vec3::new(0.34, 0.28, 0.22),
                    dark_iron,
                    Surface::Concrete,
                );
                part(
                    batch,
                    Vec3::new(0.28, 1.00, 0.04),
                    Vec3::new(0.28, 0.06, 0.22),
                    linen,
                    Surface::Felt,
                );
            }
        }
        NonGridFixtureKind::RetailShelf => {
            let rack_surf = if role == NonGridBuildingRole::WarehouseDepot {
                Surface::Sheet
            } else {
                Surface::Oak
            };
            let rack_tint = if rack_surf == Surface::Sheet {
                steel
            } else {
                oak
            };
            for sx in [-0.52_f32, 0.52] {
                part(
                    batch,
                    Vec3::new(sx, 0.78, 0.0),
                    Vec3::new(0.06, 1.56, 0.44),
                    rack_tint,
                    rack_surf,
                );
            }
            for (ti, sy) in [0.22_f32, 0.72, 1.22].into_iter().enumerate() {
                part(
                    batch,
                    Vec3::new(0.0, sy, 0.0),
                    Vec3::new(1.04, 0.05, 0.42),
                    pine,
                    rack_surf,
                );
                for bi in 0..3 {
                    let bx = -0.30 + bi as f32 * 0.30;
                    let g_tint = goods_palette[((h as usize) + ti * 3 + bi) % goods_palette.len()];
                    part(
                        batch,
                        Vec3::new(bx, sy + 0.16, 0.02),
                        Vec3::new(0.22, 0.26, 0.26),
                        g_tint,
                        Surface::Felt,
                    );
                }
            }
        }
        NonGridFixtureKind::BookshopShelf => {
            for sx in [-0.54_f32, 0.54] {
                part(
                    batch,
                    Vec3::new(sx, 0.86, 0.0),
                    Vec3::new(0.06, 1.72, 0.36),
                    walnut,
                    Surface::LibraryReadingOak,
                );
            }
            part(
                batch,
                Vec3::new(0.0, 0.86, -0.16),
                Vec3::new(1.08, 1.72, 0.04),
                oak,
                Surface::LibraryReadingOak,
            );
            for (ti, sy) in [0.20_f32, 0.62, 1.04, 1.46].into_iter().enumerate() {
                part(
                    batch,
                    Vec3::new(0.0, sy, 0.0),
                    Vec3::new(1.08, 0.045, 0.34),
                    oak,
                    Surface::LibraryReadingOak,
                );
                for bi in 0..4 {
                    let bx = -0.36 + bi as f32 * 0.24;
                    let b_tint = goods_palette[((h as usize) + ti * 2 + bi) % goods_palette.len()];
                    part(
                        batch,
                        Vec3::new(bx, sy + 0.15, 0.02),
                        Vec3::new(0.19, 0.24, 0.20),
                        b_tint,
                        Surface::CinemaCloth,
                    );
                }
            }
        }
        NonGridFixtureKind::EntertainmentSeat => {
            part(
                batch,
                Vec3::new(0.0, 0.26, 0.0),
                Vec3::new(0.96, 0.32, 0.72),
                blanket,
                Surface::CinemaCloth,
            );
            part(
                batch,
                Vec3::new(0.0, 0.62, -0.28),
                Vec3::new(0.96, 0.46, 0.18),
                blanket,
                Surface::CinemaCloth,
            );
            for ax in [-0.42_f32, 0.42] {
                part(
                    batch,
                    Vec3::new(ax, 0.46, 0.02),
                    Vec3::new(0.14, 0.24, 0.66),
                    walnut,
                    Surface::Oak,
                );
            }
            part(
                batch,
                Vec3::new(0.0, 0.22, 0.62),
                Vec3::new(0.68, 0.38, 0.40),
                oak,
                Surface::Oak,
            );
        }
        NonGridFixtureKind::ArcadeCabinet => {
            part(
                batch,
                Vec3::new(0.0, 0.84, 0.0),
                Vec3::new(0.66, 1.68, 0.62),
                color([0.20, 0.26, 0.42], 1.0),
                Surface::Concrete,
            );
            part(
                batch,
                Vec3::new(0.0, 1.18, 0.28),
                Vec3::new(0.54, 0.42, 0.08),
                color([0.24, 0.68, 0.72], 1.0),
                Surface::ClinicalSheet,
            );
            part(
                batch,
                Vec3::new(0.0, 0.84, 0.34),
                Vec3::new(0.62, 0.12, 0.24),
                color([0.78, 0.28, 0.24], 1.0),
                Surface::Felt,
            );
            part(
                batch,
                Vec3::new(0.0, 1.56, 0.26),
                Vec3::new(0.58, 0.16, 0.12),
                brass,
                Surface::Felt,
            );
        }
        NonGridFixtureKind::StageSeat => {
            let velvet = color([0.62, 0.18, 0.22], 1.0);
            part(
                batch,
                Vec3::new(0.0, 0.40, 0.0),
                Vec3::new(0.58, 0.12, 0.50),
                velvet,
                Surface::CinemaCloth,
            );
            part(
                batch,
                Vec3::new(0.0, 0.74, -0.22),
                Vec3::new(0.58, 0.58, 0.12),
                velvet,
                Surface::CinemaCloth,
            );
            for ax in [-0.294_f32, 0.294] {
                part(
                    batch,
                    Vec3::new(ax, 0.34, 0.0),
                    Vec3::new(0.07, 0.56, 0.48),
                    walnut,
                    Surface::DoorTimber,
                );
            }
        }
    }
}
