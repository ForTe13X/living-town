//! Residential shell profiles belong to the finished plan and regional school.
use crate::{
    BuildingKind, BuildingPlan, Point, config::ArchitecturalEra, design::DesignSchool, sample,
};

use super::{RESIDENTIAL_ENVELOPE_REGION_GENERATOR_VERSION, RegionalWorld};

const EXTERIOR: u64 = 0xbe5c_0181_6f6b_0359;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResidentialRoofForm {
    Hip,
    StreetGable,
    SideGable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResidentialEnvelope {
    pub roof: ResidentialRoofForm,
    pub rise_per_hundred: u8,
    pub school: DesignSchool,
    pub palette: u8,
}

/// P3.4/P3.6 climate- and era-wired residential shell envelope (`overhang_cm`, `porch_depth_m`, `era`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResidentialEnvelopeV2 {
    pub base: ResidentialEnvelope,
    pub era: ArchitecturalEra,
    pub overhang_cm: u8,
    pub has_porch: bool,
    pub porch_depth_m: u8,
}

impl RegionalWorld {
    /// Select a fitted exterior without adding floor cells or moving thresholds.
    pub fn residential_envelope(&self, plan: &BuildingPlan) -> Option<ResidentialEnvelope> {
        if self.version() < RESIDENTIAL_ENVELOPE_REGION_GENERATOR_VERSION
            || plan.kind != BuildingKind::House
        {
            return None;
        }
        let school = self.design_school_at(plan.id);
        let key = sample(self.seed(), EXTERIOR, plan.id.x, plan.id.y);
        let can_hip = if let Some(upper) = plan.resolved_storeys.as_ref().and_then(|p| p.floor(1)) {
            hip_plate(upper.cells.iter().map(|cell| cell.point))
        } else {
            hip_plate(plan.tiles.iter().copied())
        };
        let roof = match (can_hip, school, (key >> 17) % 8) {
            (true, DesignSchool::ArtsAndCrafts, 0..=4)
            | (true, DesignSchool::ArtDeco | DesignSchool::Bauhaus, 0..=2) => {
                ResidentialRoofForm::Hip
            }
            (_, _, 0 | 3 | 5 | 6) => ResidentialRoofForm::StreetGable,
            _ => ResidentialRoofForm::SideGable,
        };
        let base_rise = match roof {
            ResidentialRoofForm::Hip => 32,
            ResidentialRoofForm::StreetGable => 47,
            ResidentialRoofForm::SideGable => 39,
        };
        let rise_per_hundred = if self.features.pcg_v2 {
            // Wire regional climate precipitation/snow-load & wind exposure into roof pitch!
            let climate = self.climate_at(plan.id, 15);
            let snow_boost = climate.map_or(0, |c| {
                let wet = i32::from(c.precipitation) / 90;
                let cold = if c.ambient_temp_c_tenths < 20 { 6 } else { 0 };
                let wind_flatten = if c.wind_exposure > 650 { -4 } else { 0 };
                wet + cold + wind_flatten
            });
            (i32::from(base_rise) + snow_boost).clamp(22, 68) as u8
        } else {
            base_rise
        };
        Some(ResidentialEnvelope {
            roof,
            rise_per_hundred,
            school,
            palette: ((key >> 43) % 6) as u8,
        })
    }

    pub fn residential_envelope_v2(&self, plan: &BuildingPlan) -> Option<ResidentialEnvelopeV2> {
        let base = self.residential_envelope(plan)?;
        let era = self.architectural_era_at(plan.id);
        let era_spec = self.specs().era_spec(era);
        let key = sample(self.seed(), EXTERIOR ^ 0x55aa, plan.id.x, plan.id.y);
        let climate = self.climate_at(plan.id, 196);
        let (min_p, max_p, base_overhang, porch_pct) = era_spec.map_or((28, 52, 45, 55), |s| {
            (
                s.min_roof_pitch_pct,
                s.max_roof_pitch_pct,
                s.overhang_cm,
                s.porch_probability_pct,
            )
        });
        let rise_per_hundred = base.rise_per_hundred.clamp(min_p, max_p);
        // High insolation/warmth increases overhang & porch likelihood for shade/rain shelter.
        let shade_boost = climate.map_or(0, |c| {
            i32::from(c.insolation > 560) * 10 + i32::from(c.precipitation > 520) * 8
        });
        let overhang_cm = (i32::from(base_overhang) + shade_boost).clamp(25, 85) as u8;
        let has_porch = (key % 100)
            < u64::from(porch_pct)
                + u64::from(climate.is_some_and(|c| c.base.temperature > 520)) * 12;
        let porch_depth_m = if has_porch { 2 } else { 0 };
        Some(ResidentialEnvelopeV2 {
            base: ResidentialEnvelope {
                rise_per_hundred,
                ..base
            },
            era,
            overhang_cm,
            has_porch,
            porch_depth_m,
        })
    }
}

fn hip_plate(tiles: impl Iterator<Item = Point>) -> bool {
    let mut points = tiles.peekable();
    let Some(&first) = points.peek() else {
        return false;
    };
    let (count, lo, hi) = points.fold((0_i64, first, first), |(n, lo, hi), p| {
        (
            n + 1,
            Point::new(lo.x.min(p.x), lo.y.min(p.y)),
            Point::new(hi.x.max(p.x), hi.y.max(p.y)),
        )
    });
    let width = i64::from(lo.x.abs_diff(hi.x)) + 1;
    let depth = i64::from(lo.y.abs_diff(hi.y)) + 1;
    count == width * depth && width.min(depth) >= 4 && width.max(depth) <= width.min(depth) * 3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hip_requires_a_supported_plate_across_signed_coordinates() {
        let plate = (-13..-7).flat_map(|x| (-28..-20).map(move |y| Point::new(x, y)));
        assert!(hip_plate(plate.clone()));
        assert!(!hip_plate(plate.filter(|&p| p != Point::new(-11, -23))));
        let lane = (-8..-5).flat_map(|x| (-28..-20).map(move |y| Point::new(x, y)));
        assert!(!hip_plate(lane));
    }
}
