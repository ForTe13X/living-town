use super::*;
use worldgen::furnishing::SupplyFamily;

#[cfg(test)]
#[path = "clinical_rack/tests.rs"]
mod tests;

pub(super) const WIDTH: f32 = 0.86;
pub(super) const DEPTH: f32 = 0.52;
const HEIGHT: f32 = 1.52;

#[derive(Clone, Copy)]
pub(in crate::assembly_view) struct ReserveFloor<'a> {
    pub(super) source: &'a WorldSource,
    pub(super) level: i8,
    pub(super) lod: Lod,
}

impl<'a> ReserveFloor<'a> {
    pub(in crate::assembly_view) fn grade(world: &'a Sandbox, plan: &BuildingPlan) -> Option<Self> {
        (plan.kind == BuildingKind::Hospital).then_some(Self {
            source: world.worldgen(),
            level: 0,
            lod: Lod::Near,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::assembly_view) enum ReserveRack {
    Medical,
    Linen,
}

impl ReserveRack {
    pub(in crate::assembly_view) fn at(
        source: &WorldSource,
        at: StoreyPosition,
        slot: PropRole,
    ) -> Option<Self> {
        if slot != PropRole::Shelf {
            return None;
        }
        let WorldSource::Region(region) = source else {
            return None;
        };
        match region.clinical_reserve(at)? {
            SupplyFamily::Medical => Some(Self::Medical),
            SupplyFamily::Wash => Some(Self::Linen),
            _ => None,
        }
    }

    pub(super) fn decks(self) -> [f32; 3] {
        [0.23, if self == Self::Linen { 0.83 } else { 0.72 }, 1.28]
    }

    pub(super) fn draw(self, mesh: &mut Batch, kit: &Kit, facing: u8, origin: Vec3, lod: Lod) {
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing));
        let zinc = mix_color(kit.style(Role::Shelf).color, [0.65, 0.70, 0.70], 0.88);
        let shadow = ink([75, 91, 91]);
        let bright = ink([192, 203, 202]);
        let edge = ink([137, 151, 151]);
        let stock_mark = ink(if self == Self::Medical {
            [72, 116, 138]
        } else {
            [109, 141, 120]
        });
        let mut sheet = |x, y, z, w, h, d, tint| {
            mesh.oriented_box(
                origin + rotation * Vec3::new(x, y, z),
                Vec3::new(w, h, d),
                rotation,
                tint,
            );
        };
        let upright_x = (WIDTH - 0.047) / 2.;
        let upright_z = (DEPTH - 0.042) / 2.;
        for sx in [-1., 1.] {
            for sz in [-1., 1.] {
                let (x, z) = (sx * upright_x, sz * upright_z);
                // Folded corner channels carry the decks and slotted outer flange.
                sheet(x, HEIGHT / 2., z, 0.042, HEIGHT, 0.012, zinc);
                sheet(
                    x + sx * 0.016,
                    HEIGHT / 2.,
                    z - sz * 0.015,
                    0.010,
                    HEIGHT,
                    0.042,
                    edge,
                );
                sheet(x, 0.018, z, 0.074, 0.036, 0.074, shadow);
                if lod == Lod::Near {
                    for i in 0..12 {
                        sheet(
                            x,
                            0.12 + i as f32 * 0.117,
                            z + sz * 0.007,
                            0.010,
                            0.036,
                            0.002,
                            shadow,
                        );
                    }
                    sheet(x, HEIGHT + 0.006, z, 0.047, 0.012, 0.041, bright);
                }
            }
        }
        for y in self.decks() {
            sheet(0., y - 0.013, 0., WIDTH - 0.023, 0.026, DEPTH - 0.024, zinc);
            for sz in [-1., 1.] {
                let z = sz * (DEPTH / 2. - 0.017);
                sheet(0., y - 0.043, z, WIDTH - 0.035, 0.036, 0.012, edge);
                if lod == Lod::Near {
                    sheet(
                        0.,
                        y - 0.061,
                        z - sz * 0.006,
                        WIDTH - 0.049,
                        0.006,
                        0.019,
                        bright,
                    );
                    sheet(
                        -0.21,
                        y - 0.042,
                        z + sz * 0.008,
                        0.124,
                        0.029,
                        0.005,
                        stock_mark,
                    );
                    sheet(
                        -0.21,
                        y - 0.041,
                        z + sz * 0.012,
                        0.082,
                        0.015,
                        0.003,
                        ink(PAPER),
                    );
                }
            }
            for sx in [-1., 1.] {
                sheet(
                    sx * upright_x,
                    y - 0.048,
                    0.,
                    0.020,
                    0.060,
                    DEPTH - 0.076,
                    shadow,
                );
            }
        }
        // The rear cross-brace leaves the front open for picking.
        let span = Vec2::new(2. * upright_x, 0.95);
        for sign in [-1., 1.] {
            mesh.oriented_box(
                origin + rotation * Vec3::new(0., 0.73, upright_z - 0.013 * sign),
                Vec3::new(span.length(), 0.024, 0.008),
                rotation * Quat::from_rotation_z(sign * span.y.atan2(span.x)),
                edge,
            );
        }
    }

    pub(super) fn folded_linen(self, mesh: &mut Batch, p: Vec3, scale: f32, index: usize) {
        let tint = match (self, index % 3) {
            (Self::Medical, _) => ink([172, 194, 183]),
            (_, 1) => ink([169, 191, 185]),
            (_, _) => ink([221, 223, 207]),
        };
        let mut fold = |x, y, z, w, h, d, c| {
            mesh.box_at(
                p + Vec3::new(x, y, z) * scale,
                Vec3::new(w, h, d) * scale,
                c,
            );
        };
        // One textile, doubled back over its recessed selvage.
        fold(0., 0.067, 0., 0.92, 0.134, 0.64, tint);
        fold(
            0.014,
            0.148,
            -0.014,
            0.85,
            0.028,
            0.58,
            ink([154, 172, 163]),
        );
        fold(-0.011, 0.204, -0.002, 0.88, 0.088, 0.63, tint);
        fold(-0.012, 0.14, -0.307, 0.86, 0.092, 0.050, tint);
        fold(0.28, 0.251, 0., 0.028, 0.007, 0.59, ink([95, 143, 142]));
        fold(0.336, 0.251, 0., 0.012, 0.007, 0.59, ink([115, 160, 153]));
    }
}
