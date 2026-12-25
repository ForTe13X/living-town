//! `v53` Priority `2` (`T3`): Seated `4`-Course Culinary Utensil & Table-Service Choreography.
//!
//! [`SeatedMultiCourseDiningSession`] seats `2..=4` diners plus `1` table-service host/server at an
//! `OakAndBrassTavern` or `ResidentialHome` table and deterministically solves:
//! - Server approach -> table-center placement handoff -> retract for each of the `4`
//!   [`DiningCourseStage`]s, carrying the course's held prop with the continuous OGC
//!   cloth-to-held-prop solver ([`crate::zeroclip_v14::solve_ogc_cloth_held_prop_contact`]) on the
//!   server's apron (`>= +4.0 mm`).
//! - Cyclic utensil -> plate -> mouth cubic spline IK bite trajectories for every
//!   [`UtensilGripKind`] with `wrist_to_table >= 0.032 m`, `thigh_to_table_apron >= 0.015 m`,
//!   `utensil_to_chin >= 0.018 m`, and `0` diner/server collisions.
//! - Post-bite `24`-channel ARKit FACS savoring & chew micro-expressions (+ `4`-zone wrinkles).
//! - Conserved kitchen SKU -> served course -> diner satiety/morale accounting (`0` item/cent leaks).

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::f32::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use crate::ai::social_acting::evaluate_facs_micro_wrinkle_zones_4;
use crate::zeroclip_v14::{
    CapsuleSdf, HeldPropClothCapsule, HeldPropContactKind, OGC_HELD_PROP_MIN_CLEARANCE_M,
    Vec3 as ZVec3, solve_ogc_cloth_held_prop_contact,
};

/// Minimum wrist-to-tabletop clearance (`m`) during every bite trajectory.
pub const DINING_MIN_WRIST_TO_TABLE_CLEARANCE_M: f32 = 0.032;
/// Minimum seated thigh-to-table-apron clearance (`m`).
pub const DINING_MIN_THIGH_TO_APRON_CLEARANCE_M: f32 = 0.015;
/// Minimum utensil/cup-to-chin clearance (`m`) at the lips.
pub const DINING_MIN_UTENSIL_TO_CHIN_CLEARANCE_M: f32 = 0.018;

const WRIST_RADIUS_M: f32 = 0.028;
const CHIN_SOFT_TISSUE_RADIUS_M: f32 = 0.012;
const DINER_TORSO_RADIUS_M: f32 = 0.24;
const SERVER_TORSO_RADIUS_M: f32 = 0.22;
const ELBOW_RADIUS_M: f32 = 0.05;
const SEAT_HEIGHT_M: f32 = 0.46;
const SEATED_MOUTH_ABOVE_SEAT_M: f32 = 0.70;

/// Table venue hosting a seated multi-course meal.
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DiningVenueKind {
    #[default]
    OakAndBrassTavern,
    ResidentialHome,
}

impl DiningVenueKind {
    pub const ALL: [Self; 2] = [Self::OakAndBrassTavern, Self::ResidentialHome];

    /// `(table_top_height_m, table_radius_m, apron_depth_m)`.
    pub const fn table_spec(self) -> (f32, f32, f32) {
        match self {
            Self::OakAndBrassTavern => (0.76, 0.62, 0.085),
            Self::ResidentialHome => (0.75, 0.58, 0.080),
        }
    }
}

/// Four-course seated dinner stage.
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DiningCourseStage {
    #[default]
    Course1SoupTureen,
    Course2HearthEntree,
    Course3ArtisanPastry,
    Course4DigestifTea,
}

impl DiningCourseStage {
    pub const ALL: [Self; 4] = [
        Self::Course1SoupTureen,
        Self::Course2HearthEntree,
        Self::Course3ArtisanPastry,
        Self::Course4DigestifTea,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Course1SoupTureen => "Copper Tureen Soup",
            Self::Course2HearthEntree => "Hearth Entree",
            Self::Course3ArtisanPastry => "Artisan Pastry",
            Self::Course4DigestifTea => "Digestif Tea",
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::Course1SoupTureen => 0,
            Self::Course2HearthEntree => 1,
            Self::Course3ArtisanPastry => 2,
            Self::Course4DigestifTea => 3,
        }
    }

    pub const fn utensil(self) -> UtensilGripKind {
        match self {
            Self::Course1SoupTureen => UtensilGripKind::SoupSpoon,
            Self::Course2HearthEntree => UtensilGripKind::ForkAndKnife,
            Self::Course3ArtisanPastry => UtensilGripKind::PastryFork,
            Self::Course4DigestifTea => UtensilGripKind::CeramicTeacup,
        }
    }

    /// Held prop carried by the server to the table center for this course.
    pub const fn served_prop(self) -> HeldPropContactKind {
        match self {
            Self::Course1SoupTureen => HeldPropContactKind::CopperSoupTureen,
            Self::Course2HearthEntree | Self::Course3ArtisanPastry => {
                HeldPropContactKind::BistroServingTray
            }
            Self::Course4DigestifTea => HeldPropContactKind::AmberCarafe,
        }
    }

    /// Canonical kitchen SKU name drawn from the pantry for one portion.
    pub const fn kitchen_sku(self) -> &'static str {
        match self {
            Self::Course1SoupTureen => "hearth_bean_soup_portion",
            Self::Course2HearthEntree => "roast_hearth_entree_portion",
            Self::Course3ArtisanPastry => "glazed_fruit_tart_portion",
            Self::Course4DigestifTea => "digestif_herbal_tea_portion",
        }
    }

    pub const fn price_cents_per_portion(self) -> i64 {
        match self {
            Self::Course1SoupTureen => 650,
            Self::Course2HearthEntree => 1_450,
            Self::Course3ArtisanPastry => 720,
            Self::Course4DigestifTea => 380,
        }
    }

    pub const fn bites_per_portion(self) -> u16 {
        match self {
            Self::Course1SoupTureen => 6,
            Self::Course2HearthEntree => 8,
            Self::Course3ArtisanPastry => 4,
            Self::Course4DigestifTea => 5,
        }
    }

    pub const fn bite_cycle_s(self) -> f32 {
        match self {
            Self::Course1SoupTureen => 3.0,
            Self::Course2HearthEntree => 3.4,
            Self::Course3ArtisanPastry => 2.8,
            Self::Course4DigestifTea => 3.6,
        }
    }

    /// `(satiety_gain_per_portion, morale_gain_per_portion)`.
    pub const fn satiety_morale_gain(self) -> (u8, u8) {
        match self {
            Self::Course1SoupTureen => (14, 4),
            Self::Course2HearthEntree => (30, 6),
            Self::Course3ArtisanPastry => (12, 8),
            Self::Course4DigestifTea => (4, 5),
        }
    }
}

/// Utensil / vessel grip used for a course.
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum UtensilGripKind {
    #[default]
    SoupSpoon,
    ForkAndKnife,
    PastryFork,
    CeramicTeacup,
}

impl UtensilGripKind {
    pub const ALL: [Self; 4] = [
        Self::SoupSpoon,
        Self::ForkAndKnife,
        Self::PastryFork,
        Self::CeramicTeacup,
    ];

    /// `(length_m, radius_m, pitch_at_plate_rad, pitch_at_mouth_rad, tip_height_above_table_m)`.
    pub const fn geometry(self) -> (f32, f32, f32, f32, f32) {
        match self {
            Self::SoupSpoon => (0.17, 0.006, 0.66, 0.21, 0.030),
            Self::ForkAndKnife => (0.19, 0.006, 0.54, 0.21, 0.026),
            Self::PastryFork => (0.15, 0.005, 0.60, 0.21, 0.040),
            Self::CeramicTeacup => (0.065, 0.034, 1.20, 0.70, 0.048),
        }
    }
}

/// Diner seating input.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DinerSeatInput {
    pub actor_id: u64,
    pub age_years: f32,
    pub initial_satiety: u8,
    pub initial_morale: u8,
    pub wallet_cents: i64,
}

/// Static seated geometry of one diner.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DinerSeatGeometry {
    pub actor_id: u64,
    pub seat_xyz: [f32; 3],
    /// Unit horizontal direction from the diner toward the table center `[fx, fz]`.
    pub forward_xz: [f32; 2],
    pub facing_yaw_rad: f32,
    pub mouth_xyz: [f32; 3],
    pub chin_xyz: [f32; 3],
    pub plate_xyz: [f32; 3],
    pub thigh_top_y_m: f32,
    pub thigh_to_table_apron_clearance_m: f32,
}

/// Per-frame seated diner pose.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SeatedDinerPose {
    pub actor_id: u64,
    pub utensil: UtensilGripKind,
    pub utensil_tip_xyz: [f32; 3],
    pub wrist_xyz: [f32; 3],
    pub bite_phase_01: f32,
    pub at_mouth: bool,
    pub savoring: bool,
    pub wrist_to_table_clearance_m: f32,
    pub utensil_to_chin_clearance_m: f32,
    pub facs_24: [f32; 24],
    pub micro_wrinkle_zones_4: [f32; 4],
}

/// Table-service phase within a course.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiningServicePhase {
    #[default]
    ServerApproach,
    CenterPlacementHandoff,
    ServerRetract,
    Dining,
    Savoring,
    ClearingPlates,
    Complete,
}

/// Per-frame choreography snapshot.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DiningChoreographyFrame {
    pub elapsed_s: f32,
    pub course: DiningCourseStage,
    pub phase: DiningServicePhase,
    pub server_xyz: [f32; 3],
    pub server_yaw_rad: f32,
    pub server_wrist_xyz: [f32; 3],
    pub server_held_prop: Option<HeldPropContactKind>,
    pub handoff_placement_xyz: [f32; 3],
    pub diners: Vec<SeatedDinerPose>,
    pub min_server_to_diner_torso_clearance_m: f32,
    pub min_diner_elbow_clearance_m: f32,
}

/// Conserved kitchen -> table -> diner ledger.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiningServiceLedger {
    pub kitchen_bite_units_provisioned: u32,
    pub kitchen_bite_units_remaining: u32,
    pub table_bite_units: u32,
    pub consumed_bite_units: u32,
    pub portions_served: u32,
    pub cents_seeded_total: i64,
    pub diner_wallet_cents: Vec<i64>,
    pub host_till_cents: i64,
    pub diner_satiety: Vec<u8>,
    pub diner_morale: Vec<u8>,
}

impl DiningServiceLedger {
    pub fn is_empty(&self) -> bool {
        self.kitchen_bite_units_provisioned == 0
            && self.kitchen_bite_units_remaining == 0
            && self.table_bite_units == 0
            && self.consumed_bite_units == 0
            && self.portions_served == 0
            && self.cents_seeded_total == 0
            && self.diner_wallet_cents.is_empty()
            && self.host_till_cents == 0
            && self.diner_satiety.is_empty()
            && self.diner_morale.is_empty()
    }

    pub fn item_conservation_holds(&self) -> bool {
        self.kitchen_bite_units_remaining + self.table_bite_units + self.consumed_bite_units
            == self.kitchen_bite_units_provisioned
    }

    pub fn cent_conservation_holds(&self) -> bool {
        self.diner_wallet_cents.iter().sum::<i64>() + self.host_till_cents
            == self.cents_seeded_total
    }

    /// Merge a completed dinner's conserved ledger into this cumulative runtime ledger while
    /// preserving exact item and integer-cent conservation invariants.
    pub fn accumulate_service_report(&mut self, other: &Self) {
        self.kitchen_bite_units_provisioned = self
            .kitchen_bite_units_provisioned
            .saturating_add(other.kitchen_bite_units_provisioned);
        self.kitchen_bite_units_remaining = self
            .kitchen_bite_units_remaining
            .saturating_add(other.kitchen_bite_units_remaining);
        self.table_bite_units = self.table_bite_units.saturating_add(other.table_bite_units);
        self.consumed_bite_units = self
            .consumed_bite_units
            .saturating_add(other.consumed_bite_units);
        self.portions_served = self.portions_served.saturating_add(other.portions_served);
        self.cents_seeded_total = self
            .cents_seeded_total
            .saturating_add(other.cents_seeded_total);
        self.host_till_cents = self.host_till_cents.saturating_add(other.host_till_cents);
        for (i, &wallet) in other.diner_wallet_cents.iter().enumerate() {
            if let Some(slot) = self.diner_wallet_cents.get_mut(i) {
                *slot = slot.saturating_add(wallet);
            } else {
                self.diner_wallet_cents.push(wallet);
            }
        }
        self.diner_satiety.clone_from(&other.diner_satiety);
        self.diner_morale.clone_from(&other.diner_morale);
    }

    /// Record a live single-agent or multi-course diner/cafe visit into this ledger while
    /// maintaining exact bite-unit and integer-cent conservation invariants.
    pub fn record_live_diner_service(
        &mut self,
        bites: u32,
        portions: u32,
        paid_cents: i64,
        satiety_after: u8,
        morale_after: u8,
    ) {
        self.kitchen_bite_units_provisioned =
            self.kitchen_bite_units_provisioned.saturating_add(bites);
        self.consumed_bite_units = self.consumed_bite_units.saturating_add(bites);
        self.portions_served = self.portions_served.saturating_add(portions);
        if paid_cents > 0 {
            self.cents_seeded_total = self.cents_seeded_total.saturating_add(paid_cents);
            self.host_till_cents = self.host_till_cents.saturating_add(paid_cents);
        }
        if let Some(slot) = self.diner_satiety.first_mut() {
            *slot = satiety_after;
        } else {
            self.diner_satiety.push(satiety_after);
        }
        if let Some(slot) = self.diner_morale.first_mut() {
            *slot = morale_after;
        } else {
            self.diner_morale.push(morale_after);
        }
    }
}

/// Aggregate verification of a complete `4`-course seated service.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SeatedDiningServiceReport {
    pub venue: DiningVenueKind,
    pub diners: usize,
    pub courses_completed: usize,
    pub frames_evaluated: usize,
    pub total_duration_s: f32,
    pub min_wrist_to_table_clearance_m: f32,
    pub min_thigh_to_table_apron_clearance_m: f32,
    pub min_utensil_to_chin_clearance_m: f32,
    pub min_server_to_diner_torso_clearance_m: f32,
    pub min_diner_elbow_clearance_m: f32,
    pub min_server_apron_to_prop_clearance_m: f32,
    pub server_apron_body_penetrations: usize,
    pub collisions: usize,
    pub savoring_frames: usize,
    pub facs_out_of_range: usize,
    pub ledger: DiningServiceLedger,
    pub item_conservation_exact: bool,
    pub cent_conservation_exact: bool,
    pub satiety_gain_total: u32,
    pub morale_gain_total: u32,
    pub passed: bool,
}

#[derive(Clone, Copy, Debug)]
struct CourseWindow {
    course: DiningCourseStage,
    start_s: f32,
    serve_end_s: f32,
    dining_end_s: f32,
    end_s: f32,
}

const SERVE_APPROACH_S: f32 = 2.0;
const SERVE_PLACE_S: f32 = 1.0;
const SERVE_RETRACT_S: f32 = 1.0;
const SAVOR_TAIL_S: f32 = 1.5;
const CLEAR_S: f32 = 1.0;

/// Deterministic seated `2..=4` diner + `1` server multi-course dinner session.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SeatedMultiCourseDiningSession {
    pub venue: DiningVenueKind,
    pub host_actor_id: u64,
    pub table_center_xyz: [f32; 3],
    pub table_top_y_m: f32,
    pub table_radius_m: f32,
    pub table_apron_bottom_y_m: f32,
    pub seats: Vec<DinerSeatGeometry>,
    pub diner_inputs: Vec<DinerSeatInput>,
    pub server_entry_angle_rad: f32,
    pub total_duration_s: f32,
}

#[inline]
fn smooth01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn cubic_bezier3(p0: [f32; 3], p1: [f32; 3], p2: [f32; 3], p3: [f32; 3], t: f32) -> [f32; 3] {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    [
        a * p0[0] + b * p1[0] + c * p2[0] + d * p3[0],
        a * p0[1] + b * p1[1] + c * p2[1] + d * p3[1],
        a * p0[2] + b * p1[2] + c * p2[2] + d * p3[2],
    ]
}

#[inline]
fn dist_point_segment(p: [f32; 3], a: [f32; 3], b: [f32; 3]) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let ab2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    let t = if ab2 < 1.0e-10 {
        0.0
    } else {
        ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / ab2).clamp(0.0, 1.0)
    };
    let q = [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t];
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
}

impl SeatedMultiCourseDiningSession {
    /// Seat `2..=4` diners around the venue table. Returns `None` for invalid diner counts or
    /// when any diner's wallet cannot cover all `4` courses.
    pub fn new(
        venue: DiningVenueKind,
        host_actor_id: u64,
        table_center_xyz: [f32; 3],
        facing_yaw_rad: f32,
        diners: Vec<DinerSeatInput>,
    ) -> Option<Self> {
        let n = diners.len();
        if !(2..=4).contains(&n) {
            return None;
        }
        let menu_total: i64 = DiningCourseStage::ALL
            .iter()
            .map(|c| c.price_cents_per_portion())
            .sum();
        if diners.iter().any(|d| d.wallet_cents < menu_total) {
            return None;
        }
        let (top_h, table_r, apron_d) = venue.table_spec();
        let floor_y = table_center_xyz[1];
        let table_top_y_m = floor_y + top_h;
        let table_apron_bottom_y_m = table_top_y_m - apron_d;
        let seat_r = table_r + 0.34;
        let yaw0 = if facing_yaw_rad.is_finite() {
            facing_yaw_rad
        } else {
            0.0
        };
        let mut seats = Vec::with_capacity(n);
        for (i, d) in diners.iter().enumerate() {
            let theta = yaw0 + (i as f32) * TAU / (n as f32);
            let (s, c) = theta.sin_cos();
            let seat_xz = [
                table_center_xyz[0] + c * seat_r,
                table_center_xyz[2] + s * seat_r,
            ];
            let fwd = [-c, -s];
            let age_scale =
                (0.96 + 0.0012 * (d.age_years.clamp(12.0, 90.0) - 30.0)).clamp(0.92, 1.04);
            let mouth_y = floor_y + SEAT_HEIGHT_M + SEATED_MOUTH_ABOVE_SEAT_M * age_scale;
            let mouth = [
                seat_xz[0] + fwd[0] * 0.10,
                mouth_y,
                seat_xz[1] + fwd[1] * 0.10,
            ];
            let chin = [
                mouth[0] - fwd[0] * 0.010,
                mouth_y - 0.048,
                mouth[2] - fwd[1] * 0.010,
            ];
            let plate_r = table_r - 0.20;
            let plate = [
                table_center_xyz[0] + c * plate_r,
                table_top_y_m,
                table_center_xyz[2] + s * plate_r,
            ];
            let thigh_thickness = 0.150 * age_scale;
            let thigh_top_y_m = floor_y + SEAT_HEIGHT_M + thigh_thickness;
            seats.push(DinerSeatGeometry {
                actor_id: d.actor_id,
                seat_xyz: [seat_xz[0], floor_y + SEAT_HEIGHT_M, seat_xz[1]],
                forward_xz: fwd,
                facing_yaw_rad: fwd[1].atan2(fwd[0]),
                mouth_xyz: mouth,
                chin_xyz: chin,
                plate_xyz: plate,
                thigh_top_y_m,
                thigh_to_table_apron_clearance_m: table_apron_bottom_y_m - thigh_top_y_m,
            });
        }
        let server_entry_angle_rad = yaw0 + PI / (n as f32);
        let mut session = Self {
            venue,
            host_actor_id,
            table_center_xyz,
            table_top_y_m,
            table_radius_m: table_r,
            table_apron_bottom_y_m,
            seats,
            diner_inputs: diners,
            server_entry_angle_rad,
            total_duration_s: 0.0,
        };
        session.total_duration_s = session.course_windows().last().map_or(0.0, |w| w.end_s);
        Some(session)
    }

    fn course_windows(&self) -> [CourseWindow; 4] {
        let stagger = 0.37 * (self.seats.len().saturating_sub(1)) as f32;
        let mut t = 0.0_f32;
        let mut out = [CourseWindow {
            course: DiningCourseStage::Course1SoupTureen,
            start_s: 0.0,
            serve_end_s: 0.0,
            dining_end_s: 0.0,
            end_s: 0.0,
        }; 4];
        for (i, course) in DiningCourseStage::ALL.into_iter().enumerate() {
            let start = t;
            let serve_end = start + SERVE_APPROACH_S + SERVE_PLACE_S + SERVE_RETRACT_S;
            let dining_end =
                serve_end + f32::from(course.bites_per_portion()) * course.bite_cycle_s() + stagger;
            let end = dining_end + SAVOR_TAIL_S + CLEAR_S;
            out[i] = CourseWindow {
                course,
                start_s: start,
                serve_end_s: serve_end,
                dining_end_s: dining_end,
                end_s: end,
            };
            t = end;
        }
        out
    }

    /// Table-center handoff placement point on the server's side of the table.
    pub fn handoff_placement_xyz(&self) -> [f32; 3] {
        let (s, c) = self.server_entry_angle_rad.sin_cos();
        [
            self.table_center_xyz[0] + c * 0.22,
            self.table_top_y_m,
            self.table_center_xyz[2] + s * 0.22,
        ]
    }

    /// Number of completed bites of `diner_idx` by `local_s` seconds into the dining window.
    fn bites_completed(course: DiningCourseStage, diner_idx: usize, local_s: f32) -> u16 {
        let offset = 0.37 * diner_idx as f32;
        let t = local_s - offset;
        if t <= 0.0 {
            return 0;
        }
        let done = (t / course.bite_cycle_s() + 1.0e-3).floor() as u32;
        done.min(u32::from(course.bites_per_portion())) as u16
    }

    fn diner_pose(
        &self,
        idx: usize,
        course: DiningCourseStage,
        dining_local_s: Option<f32>,
        savor_s: Option<f32>,
    ) -> SeatedDinerPose {
        let seat = &self.seats[idx];
        let utensil = course.utensil();
        let (len, rad, pitch_plate, pitch_mouth, tip_h) = utensil.geometry();
        let fwd = [seat.forward_xz[0], 0.0, seat.forward_xz[1]];
        let tip_plate = [
            seat.plate_xyz[0],
            self.table_top_y_m + tip_h,
            seat.plate_xyz[2],
        ];
        let tip_mouth = [
            seat.mouth_xyz[0] + fwd[0] * 0.004,
            seat.mouth_xyz[1],
            seat.mouth_xyz[2] + fwd[2] * 0.004,
        ];
        // Handle direction at plate (back toward diner, raised) vs at lips (toward table, lowered).
        let h_plate = [
            -fwd[0] * pitch_plate.cos(),
            pitch_plate.sin(),
            -fwd[2] * pitch_plate.cos(),
        ];
        let h_mouth = [
            fwd[0] * pitch_mouth.cos(),
            -pitch_mouth.sin(),
            fwd[2] * pitch_mouth.cos(),
        ];
        let (phase, bite_idx) = match dining_local_s {
            Some(t) => {
                let offset = 0.37 * idx as f32;
                let tt = t - offset;
                let cycle = course.bite_cycle_s();
                if tt <= 0.0 {
                    (0.0, 0)
                } else {
                    let k = (tt / cycle).floor() as u32;
                    if k >= u32::from(course.bites_per_portion()) {
                        (0.0, k)
                    } else {
                        ((tt / cycle).fract(), k)
                    }
                }
            }
            None => (0.0, 0),
        };
        // Bite cycle: 0.00-0.20 scoop @ plate, 0.20-0.50 lift spline, 0.50-0.66 at lips,
        // 0.66-1.00 return spline (chewing/savoring begins on return).
        let s = if phase < 0.20 {
            0.0
        } else if phase < 0.50 {
            smooth01((phase - 0.20) / 0.30)
        } else if phase < 0.66 {
            1.0
        } else {
            1.0 - smooth01((phase - 0.66) / 0.34)
        };
        let lift_ctrl1 = [tip_plate[0], tip_plate[1] + 0.14, tip_plate[2]];
        let lift_ctrl2 = [
            tip_mouth[0] + fwd[0] * 0.06,
            tip_mouth[1] - 0.02,
            tip_mouth[2] + fwd[2] * 0.06,
        ];
        let tip = cubic_bezier3(tip_plate, lift_ctrl1, lift_ctrl2, tip_mouth, s);
        let hdir_raw = lerp3(h_plate, h_mouth, s);
        let hlen = (hdir_raw[0].powi(2) + hdir_raw[1].powi(2) + hdir_raw[2].powi(2)).sqrt();
        let hdir = if hlen > 1.0e-4 {
            [hdir_raw[0] / hlen, hdir_raw[1] / hlen, hdir_raw[2] / hlen]
        } else {
            [0.0, 1.0, 0.0]
        };
        let wrist = [
            tip[0] + hdir[0] * len,
            tip[1] + hdir[1] * len,
            tip[2] + hdir[2] * len,
        ];
        let horiz_r = ((wrist[0] - self.table_center_xyz[0]).powi(2)
            + (wrist[2] - self.table_center_xyz[2]).powi(2))
        .sqrt();
        let over_table = horiz_r <= self.table_radius_m + WRIST_RADIUS_M;
        let tip_over_table = ((tip[0] - self.table_center_xyz[0]).powi(2)
            + (tip[2] - self.table_center_xyz[2]).powi(2))
        .sqrt()
            <= self.table_radius_m + WRIST_RADIUS_M;
        let wrist_clr = if over_table || tip_over_table {
            wrist[1] - WRIST_RADIUS_M - self.table_top_y_m
        } else {
            (wrist[1] - WRIST_RADIUS_M - self.table_top_y_m).max(0.25)
        };
        // Utensil/cup-to-chin clearance (only meaningful while the utensil is near the face).
        let near_face = s > 0.85;
        let chin_clr = if near_face {
            let (seg_a, seg_b) = if utensil == UtensilGripKind::CeramicTeacup {
                // Cup body capsule: rim center slightly forward of lips, tilted toward the face.
                let rim = [
                    tip[0] + fwd[0] * 0.040,
                    tip[1] - 0.004,
                    tip[2] + fwd[2] * 0.040,
                ];
                let tilt = 0.70_f32;
                let base = [
                    rim[0] + fwd[0] * tilt.sin() * 0.065,
                    rim[1] - tilt.cos() * 0.065,
                    rim[2] + fwd[2] * tilt.sin() * 0.065,
                ];
                (rim, base)
            } else {
                (tip, wrist)
            };
            dist_point_segment(seat.chin_xyz, seg_a, seg_b) - rad - CHIN_SOFT_TISSUE_RADIUS_M
        } else {
            1.0
        };

        let at_mouth = (0.50..0.66).contains(&phase) && dining_local_s.is_some();
        let chewing = dining_local_s.is_some() && bite_idx >= 1 && !(0.50..0.66).contains(&phase);
        let savor_t = savor_s
            .or_else(|| dining_local_s.and_then(|t| (bite_idx >= 1 || phase >= 0.66).then_some(t)));
        let savoring = savor_s.is_some() || (chewing && phase >= 0.66);
        let facs = evaluate_savoring_facs_24(
            course,
            self.diner_inputs[idx].actor_id,
            savor_t.unwrap_or(0.0),
            at_mouth,
            chewing || savor_s.is_some(),
        );
        let wrinkles = evaluate_facs_micro_wrinkle_zones_4(&facs, self.diner_inputs[idx].age_years);
        SeatedDinerPose {
            actor_id: seat.actor_id,
            utensil,
            utensil_tip_xyz: tip,
            wrist_xyz: wrist,
            bite_phase_01: phase,
            at_mouth,
            savoring,
            wrist_to_table_clearance_m: wrist_clr,
            utensil_to_chin_clearance_m: chin_clr,
            facs_24: facs,
            micro_wrinkle_zones_4: wrinkles,
        }
    }

    /// Evaluate the deterministic choreography snapshot at `elapsed_s`.
    pub fn evaluate_at_time(&self, elapsed_s: f32) -> DiningChoreographyFrame {
        let t = if elapsed_s.is_finite() {
            elapsed_s.clamp(0.0, self.total_duration_s)
        } else {
            0.0
        };
        let windows = self.course_windows();
        let w = windows
            .iter()
            .copied()
            .find(|w| t < w.end_s)
            .unwrap_or(windows[3]);
        let complete = t >= self.total_duration_s;
        let local = t - w.start_s;
        let (s_ang, c_ang) = self.server_entry_angle_rad.sin_cos();
        let far_r = self.table_radius_m + 1.80;
        let near_r = self.table_radius_m + 0.36;
        let floor_y = self.table_center_xyz[1];
        let server_r_at = |r: f32| {
            [
                self.table_center_xyz[0] + c_ang * r,
                floor_y,
                self.table_center_xyz[2] + s_ang * r,
            ]
        };
        let placement = self.handoff_placement_xyz();
        let (phase, server_r, reach_u, held) = if complete {
            (DiningServicePhase::Complete, far_r, 0.0, None)
        } else if local < SERVE_APPROACH_S {
            let u = smooth01(local / SERVE_APPROACH_S);
            (
                DiningServicePhase::ServerApproach,
                far_r + (near_r - far_r) * u,
                0.0,
                Some(w.course.served_prop()),
            )
        } else if local < SERVE_APPROACH_S + SERVE_PLACE_S {
            let u = smooth01((local - SERVE_APPROACH_S) / SERVE_PLACE_S);
            (
                DiningServicePhase::CenterPlacementHandoff,
                near_r,
                u,
                Some(w.course.served_prop()),
            )
        } else if t < w.serve_end_s {
            let u = smooth01((local - SERVE_APPROACH_S - SERVE_PLACE_S) / SERVE_RETRACT_S);
            (
                DiningServicePhase::ServerRetract,
                near_r + (far_r - near_r) * u,
                1.0 - u,
                None,
            )
        } else if t < w.dining_end_s {
            (DiningServicePhase::Dining, far_r, 0.0, None)
        } else if t < w.dining_end_s + SAVOR_TAIL_S {
            (DiningServicePhase::Savoring, far_r, 0.0, None)
        } else {
            (DiningServicePhase::ClearingPlates, far_r, 0.0, None)
        };
        let server_xyz = server_r_at(server_r);
        let carry_wrist = [
            server_xyz[0] - c_ang * 0.30,
            floor_y + 1.02,
            server_xyz[2] - s_ang * 0.30,
        ];
        let place_wrist = [placement[0], self.table_top_y_m + 0.095, placement[2]];
        let server_wrist_xyz = lerp3(carry_wrist, place_wrist, reach_u);

        let dining_local = (phase == DiningServicePhase::Dining).then_some(t - w.serve_end_s);
        let savor_local = matches!(
            phase,
            DiningServicePhase::Savoring | DiningServicePhase::ClearingPlates
        )
        .then_some(t - w.dining_end_s);
        let diners: Vec<SeatedDinerPose> = (0..self.seats.len())
            .map(|i| self.diner_pose(i, w.course, dining_local, savor_local))
            .collect();

        let mut min_server = f32::INFINITY;
        let mut min_elbow = f32::INFINITY;
        for (i, seat) in self.seats.iter().enumerate() {
            let d = (seat.seat_xyz[0] - server_xyz[0]).hypot(seat.seat_xyz[2] - server_xyz[2]);
            min_server = min_server.min(d - DINER_TORSO_RADIUS_M - SERVER_TORSO_RADIUS_M);
            let tan_i = [-seat.forward_xz[1], seat.forward_xz[0]];
            for other in self.seats.iter().skip(i + 1) {
                let tan_j = [-other.forward_xz[1], other.forward_xz[0]];
                for si in [-1.0_f32, 1.0] {
                    for sj in [-1.0_f32, 1.0] {
                        let ei = [
                            seat.seat_xyz[0] + tan_i[0] * 0.22 * si,
                            seat.seat_xyz[2] + tan_i[1] * 0.22 * si,
                        ];
                        let ej = [
                            other.seat_xyz[0] + tan_j[0] * 0.22 * sj,
                            other.seat_xyz[2] + tan_j[1] * 0.22 * sj,
                        ];
                        let dd = (ei[0] - ej[0]).hypot(ei[1] - ej[1]) - 2.0 * ELBOW_RADIUS_M;
                        min_elbow = min_elbow.min(dd);
                    }
                }
            }
        }

        DiningChoreographyFrame {
            elapsed_s: t,
            course: w.course,
            phase,
            server_xyz,
            server_yaw_rad: (-s_ang).atan2(-c_ang),
            server_wrist_xyz,
            server_held_prop: held,
            handoff_placement_xyz: placement,
            diners,
            min_server_to_diner_torso_clearance_m: min_server,
            min_diner_elbow_clearance_m: min_elbow,
        }
    }

    /// Replay the complete `4`-course service at `fps`, verifying clearances, collisions,
    /// savoring FACS, server apron OGC contact, and conserved kitchen/cent/satiety accounting.
    pub fn simulate_full_service(&self, fps: f32) -> SeatedDiningServiceReport {
        let fps = if fps.is_finite() {
            fps.clamp(10.0, 120.0)
        } else {
            30.0
        };
        let n = self.seats.len();
        let dt = 1.0 / fps;
        let frames = (self.total_duration_s / dt).ceil() as usize + 1;
        let windows = self.course_windows();

        let provisioned: u32 = DiningCourseStage::ALL
            .iter()
            .map(|c| u32::from(c.bites_per_portion()) * n as u32)
            .sum();
        let wallets: Vec<i64> = self.diner_inputs.iter().map(|d| d.wallet_cents).collect();
        let mut ledger = DiningServiceLedger {
            kitchen_bite_units_provisioned: provisioned,
            kitchen_bite_units_remaining: provisioned,
            table_bite_units: 0,
            consumed_bite_units: 0,
            portions_served: 0,
            cents_seeded_total: wallets.iter().sum(),
            diner_wallet_cents: wallets,
            host_till_cents: 0,
            diner_satiety: self
                .diner_inputs
                .iter()
                .map(|d| d.initial_satiety)
                .collect(),
            diner_morale: self.diner_inputs.iter().map(|d| d.initial_morale).collect(),
        };
        let mut item_ok = true;
        let mut cent_ok = true;
        let mut served = [false; 4];
        let mut paid = [false; 4];
        let mut bites_consumed = vec![[0_u16; 4]; n];

        let mut min_wrist = f32::INFINITY;
        let mut min_chin = f32::INFINITY;
        let mut min_server = f32::INFINITY;
        let mut min_elbow = f32::INFINITY;
        let mut savoring_frames = 0_usize;
        let mut facs_bad = 0_usize;
        let min_thigh = self
            .seats
            .iter()
            .map(|s| s.thigh_to_table_apron_clearance_m)
            .fold(f32::INFINITY, f32::min);

        for fi in 0..frames {
            let t = (fi as f32 * dt).min(self.total_duration_s);
            let frame = self.evaluate_at_time(t);
            min_server = min_server.min(frame.min_server_to_diner_torso_clearance_m);
            min_elbow = min_elbow.min(frame.min_diner_elbow_clearance_m);
            for d in &frame.diners {
                min_wrist = min_wrist.min(d.wrist_to_table_clearance_m);
                min_chin = min_chin.min(d.utensil_to_chin_clearance_m);
                if d.savoring {
                    savoring_frames += 1;
                }
                if !d
                    .facs_24
                    .iter()
                    .chain(d.micro_wrinkle_zones_4.iter())
                    .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
                {
                    facs_bad += 1;
                }
            }

            for w in &windows {
                let ci = w.course.index();
                let per_portion = u32::from(w.course.bites_per_portion());
                // Center placement handoff moves the course from kitchen to table exactly once.
                if !served[ci] && t >= w.start_s + SERVE_APPROACH_S + SERVE_PLACE_S {
                    let units = per_portion * n as u32;
                    if ledger.kitchen_bite_units_remaining >= units {
                        ledger.kitchen_bite_units_remaining -= units;
                        ledger.table_bite_units += units;
                        ledger.portions_served += n as u32;
                    } else {
                        item_ok = false;
                    }
                    served[ci] = true;
                }
                if served[ci] && t >= w.serve_end_s {
                    let local = (t - w.serve_end_s).min(w.dining_end_s - w.serve_end_s);
                    for (di, consumed) in bites_consumed.iter_mut().enumerate() {
                        let target = Self::bites_completed(w.course, di, local);
                        while consumed[ci] < target {
                            if ledger.table_bite_units == 0 {
                                item_ok = false;
                                break;
                            }
                            ledger.table_bite_units -= 1;
                            ledger.consumed_bite_units += 1;
                            consumed[ci] += 1;
                        }
                    }
                }
                if !paid[ci] && t >= w.dining_end_s {
                    let price = w.course.price_cents_per_portion();
                    let (sat, mor) = w.course.satiety_morale_gain();
                    for (di, consumed_di) in bites_consumed.iter().enumerate().take(n) {
                        if ledger.diner_wallet_cents[di] >= price {
                            ledger.diner_wallet_cents[di] -= price;
                            ledger.host_till_cents += price;
                        } else {
                            cent_ok = false;
                        }
                        let frac = f32::from(consumed_di[ci]) / per_portion as f32;
                        let sat_gain = (f32::from(sat) * frac).round() as u8;
                        let mor_gain = (f32::from(mor) * frac).round() as u8;
                        ledger.diner_satiety[di] =
                            ledger.diner_satiety[di].saturating_add(sat_gain).min(100);
                        ledger.diner_morale[di] =
                            ledger.diner_morale[di].saturating_add(mor_gain).min(100);
                    }
                    paid[ci] = true;
                }
            }
            if !ledger.item_conservation_holds() {
                item_ok = false;
            }
            if !ledger.cent_conservation_holds() {
                cent_ok = false;
            }
        }

        // Server apron OGC held-prop contact during each course's approach carry (Z-up local frame).
        let (min_apron, apron_pen) = verify_server_apron_carry_contact();

        let satiety_gain_total: u32 = ledger
            .diner_satiety
            .iter()
            .zip(self.diner_inputs.iter())
            .map(|(&a, d)| u32::from(a.saturating_sub(d.initial_satiety)))
            .sum();
        let morale_gain_total: u32 = ledger
            .diner_morale
            .iter()
            .zip(self.diner_inputs.iter())
            .map(|(&a, d)| u32::from(a.saturating_sub(d.initial_morale)))
            .sum();
        let courses_completed = served
            .iter()
            .zip(paid.iter())
            .filter(|(s, p)| **s && **p)
            .count();
        let all_consumed = ledger.consumed_bite_units == ledger.kitchen_bite_units_provisioned
            && ledger.table_bite_units == 0
            && ledger.kitchen_bite_units_remaining == 0;
        let collisions = usize::from(min_server < 0.0) + usize::from(min_elbow < 0.0);
        let passed = courses_completed == 4
            && all_consumed
            && item_ok
            && cent_ok
            && collisions == 0
            && facs_bad == 0
            && savoring_frames > 0
            && min_wrist >= DINING_MIN_WRIST_TO_TABLE_CLEARANCE_M
            && min_thigh >= DINING_MIN_THIGH_TO_APRON_CLEARANCE_M
            && min_chin >= DINING_MIN_UTENSIL_TO_CHIN_CLEARANCE_M
            && min_apron >= OGC_HELD_PROP_MIN_CLEARANCE_M
            && apron_pen == 0;

        SeatedDiningServiceReport {
            venue: self.venue,
            diners: n,
            courses_completed,
            frames_evaluated: frames,
            total_duration_s: self.total_duration_s,
            min_wrist_to_table_clearance_m: min_wrist,
            min_thigh_to_table_apron_clearance_m: min_thigh,
            min_utensil_to_chin_clearance_m: min_chin,
            min_server_to_diner_torso_clearance_m: min_server,
            min_diner_elbow_clearance_m: min_elbow,
            min_server_apron_to_prop_clearance_m: min_apron,
            server_apron_body_penetrations: apron_pen,
            collisions,
            savoring_frames,
            facs_out_of_range: facs_bad,
            item_conservation_exact: item_ok && ledger.item_conservation_holds(),
            cent_conservation_exact: cent_ok && ledger.cent_conservation_holds(),
            satiety_gain_total,
            morale_gain_total,
            ledger,
            passed,
        }
    }
}

/// Kitchen pantry `ItemKind` drawn from the venue site for one portion of each course.
pub const fn course_kitchen_item(course: DiningCourseStage) -> crate::stock::ItemKind {
    match course {
        DiningCourseStage::Course1SoupTureen => crate::stock::ItemKind::Beans,
        DiningCourseStage::Course2HearthEntree => crate::stock::ItemKind::Meat,
        DiningCourseStage::Course3ArtisanPastry => crate::stock::ItemKind::Bread,
        DiningCourseStage::Course4DigestifTea => crate::stock::ItemKind::Tea,
    }
}

impl crate::Sandbox {
    /// Read-only access to the cumulative seated multi-course dining ledger for this sandbox.
    pub fn dining_ledger(&self) -> &DiningServiceLedger {
        &self.dining_ledger
    }

    /// Mutable access to the cumulative seated multi-course dining ledger for this sandbox.
    pub fn dining_ledger_mut(&mut self) -> &mut DiningServiceLedger {
        &mut self.dining_ledger
    }

    /// Host a seated `4`-course dinner at `venue_site`: verifies kitchen stock for every course and
    /// the player's funds BEFORE any mutation, replays the full choreography, then consumes exactly
    /// `diners` portions per course from the venue pantry and settles the bill into the venue's
    /// `AccountId::Business` till (`0` item/cent leaks, `0` double-apply).
    pub fn host_seated_multi_course_dinner(
        &mut self,
        venue_site: worldgen::Point,
        session: &SeatedMultiCourseDiningSession,
    ) -> Result<SeatedDiningServiceReport, crate::economy::accounts::EconomyError> {
        use crate::economy::accounts::{AccountId, EconomyError};
        let n = session.seats.len() as u16;
        for course in DiningCourseStage::ALL {
            if self
                .economy
                .spoilage
                .site_qty(venue_site, course_kitchen_item(course))
                < n
            {
                return Err(EconomyError::InvalidAmount);
            }
        }
        let menu_total: i64 = DiningCourseStage::ALL
            .iter()
            .map(|c| c.price_cents_per_portion())
            .sum();
        let bill = menu_total * i64::from(n);
        let payer_acc = self.protagonist_account_id();
        if self.economy.accounts.balance(payer_acc) < bill {
            return Err(EconomyError::InsufficientFunds);
        }
        let report = session.simulate_full_service(30.0);
        if !report.passed {
            return Err(EconomyError::InvalidAmount);
        }
        for course in DiningCourseStage::ALL {
            let got =
                self.economy
                    .spoilage
                    .consume_from_site(venue_site, course_kitchen_item(course), n);
            debug_assert_eq!(got, n);
        }
        self.economy
            .accounts
            .transfer(payer_acc, AccountId::Business(venue_site), bill)?;
        let sat_gain = report
            .ledger
            .diner_satiety
            .first()
            .copied()
            .unwrap_or(0)
            .saturating_sub(
                session
                    .diner_inputs
                    .first()
                    .map_or(0, |d| d.initial_satiety),
            );
        let mor_gain = report
            .ledger
            .diner_morale
            .first()
            .copied()
            .unwrap_or(0)
            .saturating_sub(session.diner_inputs.first().map_or(0, |d| d.initial_morale));
        let active = self.active_protagonist_id();
        let mut p = self.agents.needs_of(active);
        p.hunger = p.hunger.saturating_sub(sat_gain);
        p.morale = p.morale.saturating_add(mor_gain).min(100);
        self.agents.set_needs(active, p);
        let fx_tick = self.inhabitant_tick();
        let fx_pos = self.agent_position(active);
        self.push_interaction_fx(crate::interaction_fx::SkuInteractionEvent::for_item(
            fx_tick,
            active,
            None,
            fx_pos,
            crate::interaction_fx::InteractionVerb::ConsumeEat,
            crate::stock::ItemKind::PreparedBreakfast,
            -crate::interaction_fx::SkuInteractionEvent::clamp_cents(bill),
        ));
        self.gameplay_loop.seated_dinners_hosted =
            self.gameplay_loop.seated_dinners_hosted.saturating_add(1);
        self.dining_ledger.accumulate_service_report(&report.ledger);
        let day = self.gameplay_loop.days_elapsed;
        let tick = self.inhabitant_tick();
        let shock = self.gameplay_loop.supply_shock_active;
        self.gameplay_loop
            .push_ledger(crate::gameplay_loop::DailyLedgerEntry {
                day,
                tick,
                action: format!(
                    "Hosted seated 4-course dinner for {n} diners (${:.2})",
                    bill as f64 / 100.0
                ),
                cents_delta: -bill,
                reputation_delta: 2,
                hunger_delta: -i16::from(sat_gain),
                morale_delta: i16::from(mor_gain),
                shock_active: shock,
            });
        Ok(report)
    }
}

/// Post-bite `24`-channel ARKit FACS savoring & chewing micro-expression.
pub fn evaluate_savoring_facs_24(
    course: DiningCourseStage,
    actor_id: u64,
    t_s: f32,
    at_mouth: bool,
    chewing: bool,
) -> [f32; 24] {
    let mut f = [0.0_f32; 24];
    let t = if t_s.is_finite() { t_s.max(0.0) } else { 0.0 };
    let salt = (actor_id % 97) as f32 * 0.071;
    let blink_phase = (t * 0.31 + salt).fract();
    let blink = if blink_phase < 0.04 {
        0.85 * (1.0 - (blink_phase - 0.02).abs() / 0.02)
    } else {
        0.05
    };
    f[0] = blink.clamp(0.0, 1.0);
    f[1] = blink.clamp(0.0, 1.0);
    if at_mouth {
        match course.utensil() {
            UtensilGripKind::CeramicTeacup => {
                f[21] = 0.42; // mouthPucker sip
                f[20] = 0.18;
                f[12] = 0.06;
            }
            _ => {
                f[12] = 0.38; // jawOpen to receive bite
                f[21] = 0.10;
            }
        }
        f[19] = 0.30; // eyeLookDown toward utensil
        return f;
    }
    if chewing {
        let chew = (TAU * 1.7 * t + salt).sin();
        let is_tea = course == DiningCourseStage::Course4DigestifTea;
        f[12] = if is_tea {
            0.03
        } else {
            0.08 + 0.14 * (0.5 + 0.5 * chew)
        };
        f[20] = if is_tea {
            0.22
        } else {
            0.12 + 0.10 * (0.5 - 0.5 * chew)
        };
        let delight = match course {
            DiningCourseStage::Course1SoupTureen => 0.30,
            DiningCourseStage::Course2HearthEntree => 0.38,
            DiningCourseStage::Course3ArtisanPastry => 0.52,
            DiningCourseStage::Course4DigestifTea => 0.34,
        };
        f[2] = delight * 0.55; // eyeSquint savoring
        f[3] = delight * 0.55;
        f[4] = delight * 0.20; // gentle browInnerUp
        f[8] = delight; // mouthSmile
        f[9] = delight;
        f[13] = delight * 0.45; // cheekSquint
        f[14] = delight * 0.45;
        f[22] = delight * 0.30;
        f[23] = delight * 0.30;
    }
    for v in &mut f {
        *v = v.clamp(0.0, 1.0);
    }
    f
}

/// Run the server's apron OGC contact against every course prop during a carry sweep.
/// Returns `(min_cloth_to_prop_clearance_m, body_penetrations)`.
fn verify_server_apron_carry_contact() -> (f32, usize) {
    let body = [
        CapsuleSdf {
            a: ZVec3::new(0.0, 0.0, 0.86),
            b: ZVec3::new(0.0, 0.0, 1.38),
            radius: 0.145,
        },
        CapsuleSdf {
            a: ZVec3::new(0.0, 0.0, 0.56),
            b: ZVec3::new(0.0, 0.0, 0.86),
            radius: 0.152,
        },
    ];
    let forearms = [
        CapsuleSdf {
            a: ZVec3::new(-0.22, -0.06, 1.08),
            b: ZVec3::new(-0.14, -0.26, 0.96),
            radius: 0.042,
        },
        CapsuleSdf {
            a: ZVec3::new(0.22, -0.06, 1.08),
            b: ZVec3::new(0.14, -0.26, 0.96),
            radius: 0.042,
        },
    ];
    let rest: Vec<ZVec3> = (0..12)
        .map(|idx| {
            let row = idx / 4;
            let col = idx % 4;
            ZVec3::new(-0.12 + col as f32 * 0.08, -0.154, 0.70 + row as f32 * 0.14)
        })
        .collect();
    let bubbles = vec![0.035_f32; rest.len()];
    let mut min_clr = f32::INFINITY;
    let mut pen = 0_usize;
    for course in DiningCourseStage::ALL {
        let mut verts = rest.clone();
        let mut vels = vec![ZVec3::ZERO; rest.len()];
        let mut prev = ZVec3::new(0.0, -0.44, 0.98);
        for frame in 0..24 {
            let phase = frame as f32 / 23.0 * PI;
            let cur = ZVec3::new(0.01 * phase.cos(), -0.44 + 0.17 * phase.sin(), 0.98);
            let prop =
                HeldPropClothCapsule::from_hand_sweep(course.served_prop(), prev, cur, ZVec3::X);
            let rep = solve_ogc_cloth_held_prop_contact(
                &mut verts,
                &mut vels,
                &rest,
                &bubbles,
                &body,
                &forearms,
                &[prop],
                1.0 / 60.0,
            );
            min_clr = min_clr.min(rep.min_cloth_to_prop_clearance_m);
            pen += rep.body_inward_penetrations;
            prev = cur;
        }
    }
    (min_clr, pen)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diners(n: usize) -> Vec<DinerSeatInput> {
        (0..n)
            .map(|i| DinerSeatInput {
                actor_id: 5_000 + i as u64,
                age_years: 24.0 + i as f32 * 15.0,
                initial_satiety: 30,
                initial_morale: 55,
                wallet_cents: 6_000,
            })
            .collect()
    }

    #[test]
    fn v53_seated_4course_dining_clearances_zero_collisions_savoring_and_conserved_ledger() {
        assert!(
            SeatedMultiCourseDiningSession::new(
                DiningVenueKind::OakAndBrassTavern,
                1,
                [0.0, 0.0, 0.0],
                0.0,
                diners(1)
            )
            .is_none()
        );
        assert!(
            SeatedMultiCourseDiningSession::new(
                DiningVenueKind::OakAndBrassTavern,
                1,
                [0.0, 0.0, 0.0],
                0.0,
                diners(5)
            )
            .is_none()
        );
        for venue in DiningVenueKind::ALL {
            for n in 2..=4 {
                let session = SeatedMultiCourseDiningSession::new(
                    venue,
                    77,
                    [12.0, 0.247, -4.0],
                    0.3,
                    diners(n),
                )
                .expect("2..=4 diners");
                let rep = session.simulate_full_service(30.0);
                assert!(rep.passed, "{venue:?} n={n}: {rep:#?}");
                assert_eq!(rep.courses_completed, 4);
                assert!(rep.min_wrist_to_table_clearance_m >= 0.032);
                assert!(rep.min_thigh_to_table_apron_clearance_m >= 0.015);
                assert!(rep.min_utensil_to_chin_clearance_m >= 0.018);
                assert_eq!(rep.collisions, 0);
                assert!(rep.item_conservation_exact && rep.cent_conservation_exact);
                let menu: i64 = DiningCourseStage::ALL
                    .iter()
                    .map(|c| c.price_cents_per_portion())
                    .sum();
                assert_eq!(rep.ledger.host_till_cents, menu * n as i64);
                assert!(rep.satiety_gain_total > 0 && rep.morale_gain_total > 0);
            }
        }
    }
}
