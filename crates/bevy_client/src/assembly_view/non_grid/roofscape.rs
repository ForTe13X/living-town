//! The upper edge follows the fitted slab below. Distinct roof schools
//! decorate the same structure at every distance.
use super::elevations::{Mass, Slab};
use super::*;

pub(super) fn school(b: &NonGridBuilding) -> ArchitecturalGenre {
    use ArchitecturalGenre::*;
    use NonGridTypology::*;
    match b.typology {
        CivicHall => BeauxArtsHaussmann,
        RowhouseBay => match (b.style_hash >> 20) % 3 {
            0 => BeauxArtsHaussmann,
            1 => ArtsAndCrafts,
            _ => ArtDeco,
        },
        DetachedLCottage => ArtsAndCrafts,
        CornerAnchor if (b.style_hash >> 22).is_multiple_of(2) => BeauxArtsHaussmann,
        CornerAnchor => ArtDeco,
        _ => b.identity.genre,
    }
}

pub(super) fn flat(b: &NonGridBuilding) -> bool {
    matches!(
        school(b).roof_grammar(),
        RoofGrammar::FlatCantilever
            | RoofGrammar::SteppedDeco
            | RoofGrammar::MinimalMonolith
            | RoofGrammar::GreenTerrace
    )
}

pub(super) fn draw(sinks: &mut NgSinks<'_>, mass: Mass, b: &NonGridBuilding, st: &GenreStyle) {
    if mass.structure.tower {
        tower(sinks, mass, b, st);
        return;
    }
    let Slab { center, hw, hd } = mass.upper();
    let rot = mass.street;
    let to_world = |x, y, z| center + rot * Vec3::new(x, y, z);
    let eave_y = mass.section.eaves();
    let wall_y0 = mass.section.slab(0);
    let storeys = u32::from(mass.section.levels);
    let storey_h = mass.section.rise;
    let h = b.style_hash;
    let civic = b.typology == NonGridTypology::CivicHall;
    let cottage = b.typology == NonGridTypology::DetachedLCottage;
    let stone_tint = color([0.85, 0.82, 0.75], 1.);
    let trim_tint = color(st.trim_rgb, 1.);
    let wall_tint = if civic {
        stone_tint
    } else {
        color(st.wall_rgb, 1.)
    };
    let roof_tint = if civic {
        color([0.28, 0.34, 0.4], 1.)
    } else {
        color(st.roof_rgb, 1.)
    };
    if cottage {
        draw_gable_roof(
            sinks.batch,
            center,
            rot,
            hw + 0.24,
            hd + 0.24,
            eave_y,
            (hd * 0.56).clamp(1.3, 2.5),
            wall_tint,
            st.wall_surface,
            roof_tint,
            st.roof_surface,
            h,
        );
    } else {
        emit_genre_roof_and_motifs(
            sinks.batch,
            sinks.imports,
            sinks.use_glb_hvac,
            center,
            rot,
            hw,
            hd,
            wall_y0,
            eave_y,
            storeys,
            storey_h,
            3,
            school(b),
            b.identity.adaptive_reuse,
            st,
            wall_tint,
            roof_tint,
            trim_tint,
            color(st.accent_rgb, 1.),
            h,
        );
    }
    let lower = mass.structure.bands()[0];
    for (i, wing) in lower.plate.wings.into_iter().enumerate() {
        let Some(r) = wing else {
            continue;
        };
        let slab = mass.slab(r);
        let y = mass.section.slab(lower.end as i8);
        if cottage {
            draw_gable_roof(
                sinks.batch,
                slab.center,
                rot * Quat::from_rotation_y(FRAC_PI_2),
                slab.hd + 0.18,
                slab.hw + 0.18,
                y,
                (slab.hw * 0.52).clamp(1.1, 2.0),
                mul_tint(wall_tint, 0.94),
                st.wall_surface,
                roof_tint,
                st.roof_surface,
                h ^ 0x29,
            );
        } else {
            draw_flat_parapet_roof(
                sinks.batch,
                sinks.imports,
                sinks.use_glb_hvac,
                slab.center,
                rot,
                slab.hw,
                slab.hd,
                y,
                0.46,
                trim_tint,
                h ^ (0x31 + i as u64),
            );
        }
    }
    if b.typology == NonGridTypology::CornerAnchor {
        if hw >= 4.2 && hd >= 4.0 && storeys >= 4 {
            let side_x = if (h >> 26).is_multiple_of(2) {
                1.0_f32
            } else {
                -1.0
            };
            let p_off = rot * Vec3::new(side_x * (hw - 1.95), 0., 1.95 - hd);
            let pc = center + Vec3::new(p_off.x, 0.0, p_off.z);
            let ph = 1.65;
            draw_wall_box_projected(
                sinks.batch,
                pc,
                rot,
                1.92,
                1.92,
                eave_y - 0.1,
                eave_y + ph,
                wall_tint,
                st.wall_surface,
            );
            let cap_b = [
                pc + rot * Vec3::new(-2.12, eave_y + ph, -2.12),
                pc + rot * Vec3::new(-2.12, eave_y + ph, 2.12),
                pc + rot * Vec3::new(2.12, eave_y + ph, 2.12),
                pc + rot * Vec3::new(2.12, eave_y + ph, -2.12),
            ];
            let cap_t = [
                pc + rot * Vec3::new(-0.35, eave_y + ph + 1.9, -0.35),
                pc + rot * Vec3::new(-0.35, eave_y + ph + 1.9, 0.35),
                pc + rot * Vec3::new(0.35, eave_y + ph + 1.9, 0.35),
                pc + rot * Vec3::new(0.35, eave_y + ph + 1.9, -0.35),
            ];
            draw_projected_prism(sinks.batch, cap_b, cap_t, roof_tint, st.roof_surface);
        }
    } else if civic && let Some(site) = sinks.site {
        if hw >= 4.5 {
            let col_h = storey_h * 2.;
            for ci in -2..=2 {
                let px = ci as f32 * (hw * 0.30).min(1.85);
                let front = site.exposure(
                    to_world(0., 0., -hd),
                    rot * Quat::from_rotation_y(std::f32::consts::PI),
                    wall_y0,
                );
                if front.overlaps_entry(-px, 0.33) || !front.clear(-px, 0.25, 0.67, wall_y0) {
                    continue;
                }
                draw_box_projected(
                    sinks.batch,
                    to_world(px, wall_y0 + col_h * 0.5, -hd - 0.38),
                    rot,
                    Vec3::new(0.42, col_h, 0.42),
                    color([0.83, 0.80, 0.74], 1.0),
                    Surface::ResidentialLimestone,
                );
            }
            draw_box_projected(
                sinks.batch,
                to_world(0.0, wall_y0 + 0.34 + col_h, -hd - 0.36),
                rot,
                Vec3::new((hw * 1.38).min(8.4), 0.52, 0.96),
                trim_tint,
                Surface::ResidentialLimestone,
            );
        }
        // Central crowning clock cupola.
        let cup_y = eave_y + 1.92;
        draw_wall_box_projected(
            sinks.batch,
            center,
            rot,
            1.55,
            1.55,
            cup_y,
            cup_y + 2.35,
            stone_tint,
            Surface::ResidentialLimestone,
        );
        let cb = [
            to_world(-1.72, cup_y + 2.35, -1.72),
            to_world(-1.72, cup_y + 2.35, 1.72),
            to_world(1.72, cup_y + 2.35, 1.72),
            to_world(1.72, cup_y + 2.35, -1.72),
        ];
        let ct = [
            to_world(-0.22, cup_y + 4.25, -0.22),
            to_world(-0.22, cup_y + 4.25, 0.22),
            to_world(0.22, cup_y + 4.25, 0.22),
            to_world(0.22, cup_y + 4.25, -0.22),
        ];
        draw_projected_prism(
            sinks.batch,
            cb,
            ct,
            color([0.34, 0.48, 0.45], 1.0),
            Surface::Sheet,
        );
    }
}

/// GLB bounds in metres, rounded outwards in both directions. The long
/// axis follows the long side of the roof. Coarser models use this fit too.
#[derive(Clone, Copy)]
pub(in crate::assembly_view) struct RoofPlant {
    pub x: f32,
    pub z: f32,
    pub half: [f32; 2],
    pub quarter_turn: bool,
}

impl RoofPlant {
    pub fn fit(slab: Slab, h: u64) -> Option<Self> {
        const MARGIN: f32 = 0.48;
        let quarter_turn = slab.hd > slab.hw;
        let half = if quarter_turn {
            [1.52, 2.31]
        } else {
            [2.31, 1.52]
        };
        let dx = slab.hw - half[0] - MARGIN;
        let dz = slab.hd - half[1] - MARGIN;
        if dx < 0. || dz < 0. {
            return None;
        }
        let side = |i: u32| if (h >> i).is_multiple_of(2) { 1. } else { -1. };
        Some(Self {
            x: side(15) * dx * 0.72,
            z: side(22) * dz * 0.78,
            half,
            quarter_turn,
        })
    }

    fn draw(self, sinks: &mut Equipment<'_>, slab: Slab, rot: Quat, y: f32, trim: Tint) {
        let at = slab.center + rot * Vec3::new(self.x, y, self.z);
        if sinks.use_glb_hvac {
            let yaw = if self.quarter_turn { FRAC_PI_2 } else { 0. };
            sinks.imports.push(ImportedFixture {
                path: worldgen::HIGHRISE_ROOFTOP_PENTHOUSE_ASSET,
                pose: Transform::from_translation(at)
                    .with_rotation(rot * Quat::from_rotation_y(yaw)),
            });
        } else {
            draw_box_projected(
                sinks.batch,
                at + Vec3::Y * 1.23,
                rot,
                Vec3::new(2. * self.half[0], 2.46, 2. * self.half[1]),
                trim,
                Surface::TowerDressedStone,
            );
            draw_box_projected(
                sinks.batch,
                at + Vec3::Y * 2.56,
                rot,
                Vec3::new(2. * self.half[0] + 0.16, 0.2, 2. * self.half[1] + 0.16),
                mul_tint(trim, 0.72),
                Surface::Slate,
            );
        }
    }
}

pub(super) struct Equipment<'a> {
    pub batch: &'a mut Batch,
    pub imports: &'a mut Vec<ImportedFixture>,
    pub use_glb_hvac: bool,
}

pub(super) fn plant(
    mut sinks: Equipment<'_>,
    slab: Slab,
    rot: Quat,
    roof_y: f32,
    h: u64,
    hvac_count: usize,
    trim: Tint,
) {
    let equipment = RoofPlant::fit(slab, h);
    if let Some(e) = equipment {
        e.draw(&mut sinks, slab, rot, roof_y, trim);
    }
    let dx = slab.hw - 1.08;
    let dz = slab.hd - 1.08;
    if dx < 0. || dz < 0. {
        return;
    }
    let mut placed = Vec::<Vec2>::new();
    for (x, z) in [
        (dx, dz),
        (-dx, dz),
        (dx, -dz),
        (-dx, -dz),
        (0., dz),
        (0., -dz),
        (dx, 0.),
        (-dx, 0.),
    ] {
        if placed.len() >= hvac_count {
            break;
        }
        if equipment.is_some_and(|e| {
            (x - e.x).abs() < e.half[0] + 0.68 && (z - e.z).abs() < e.half[1] + 0.68
        }) || placed.iter().any(|p| p.distance(Vec2::new(x, z)) < 1.2)
        {
            continue;
        }
        placed.push(Vec2::new(x, z));
        let at = slab.center + rot * Vec3::new(x, roof_y, z);
        let rotation = rot
            * Quat::from_rotation_y(if (h >> 25).is_multiple_of(2) {
                0.
            } else {
                FRAC_PI_2
            });
        if sinks.use_glb_hvac {
            sinks.imports.push(ImportedFixture {
                path: "kits/models/courtyard-condenser.glb",
                pose: Transform::from_translation(at).with_rotation(rotation),
            });
        } else {
            sinks.batch.surface_oriented_box(
                at + Vec3::Y * 0.40,
                Vec3::new(0.92, 0.8, 0.47),
                rotation,
                color([0.52, 0.55, 0.58], 1.),
                Surface::ResidentialLimestone,
            );
        }
    }
}

fn tower(sinks: &mut NgSinks<'_>, mass: Mass, b: &NonGridBuilding, st: &GenreStyle) {
    let base = mass.slab(mass.structure.ground().main);
    let h = b.style_hash;
    let hr = worldgen::HighRiseMassingProfile::for_footprint(
        b.id,
        b.storeys,
        base.hw * 2.,
        base.hd * 2.,
        h,
    );
    let trim = color(st.trim_rgb, 1.);
    let rot = mass.street;
    for band in mass.structure.bands() {
        let slab = mass.slab(band.plate.main);
        let Slab { center, hw, hd } = slab;
        let top = mass.section.slab(band.end as i8);
        let is_roof = band.end == mass.section.levels;
        let cornice = if is_roof {
            0.23
        } else {
            (hr.cornice_height_m * 0.42).clamp(0.24, 0.44)
        };
        draw_box_projected(
            sinks.batch,
            center + Vec3::Y * (top - 0.5 * cornice),
            rot,
            Vec3::new(hw * 2. + 0.24, cornice, hd * 2. + 0.24),
            trim,
            Surface::ResidentialLimestone,
        );
        draw_box_projected(
            sinks.batch,
            center + Vec3::Y * (top + 0.01),
            rot,
            Vec3::new(hw * 2., 0.02, hd * 2.),
            color([0.34, 0.36, 0.39], 1.),
            Surface::Felt,
        );
        if is_roof {
            let ph = hr.parapet_height_m.clamp(0.45, 1.05);
            let crown = if (h >> 25).is_multiple_of(2) {
                color([0.32, 0.44, 0.42], 1.)
            } else {
                color(st.roof_rgb, 1.)
            };
            for (x, z, sx, sz) in [
                (0., hd - 0.14, 2. * hw, 0.28),
                (0., 0.14 - hd, 2. * hw, 0.28),
                (hw - 0.14, 0., 0.28, 2. * hd - 0.56),
                (0.14 - hw, 0., 0.28, 2. * hd - 0.56),
            ] {
                draw_box_projected(
                    sinks.batch,
                    center + rot * Vec3::new(x, top + ph * 0.5, z),
                    rot,
                    Vec3::new(sx, ph, sz),
                    crown,
                    Surface::ResidentialLimestone,
                );
            }
            plant(
                Equipment {
                    batch: sinks.batch,
                    imports: sinks.imports,
                    use_glb_hvac: sinks.use_glb_hvac,
                },
                slab,
                rot,
                top + 0.02,
                h,
                usize::from(hr.hvac_unit_count.clamp(1, 3)),
                trim,
            );
        } else {
            let next = mass.slab(mass.structure.level(band.end).unwrap().main);
            if hw - next.hw > 0.35 && hd - next.hd > 0.35 {
                emit_roof_railing(sinks.batch, center, rot, hw, hd, top + 0.02);
            }
        }
    }
}
