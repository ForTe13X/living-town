//! Zero-clip furniture affordance SDFs for whole-scene interactive seating, tables, beds,
//! counters, desks, pianos, and transit seats (`worldgen::furnishing::affordance`).
//!
//! All coordinates use worldgen's right-handed `Y`-up metre frame where tile `Point(x, y)` sits
//! at `[x as f32, 0.0, y as f32]` and `facing: u8` (`% 4`) rotates clockwise quarter-turns from
//! `-Z` (`0 -> (0, -1)`, `1 -> (+1, 0)`, `2 -> (0, +1)`, `3 -> (-1, 0)`).
#![warn(clippy::unwrap_used)]

use serde::{Deserialize, Serialize};

use crate::{
    Point, PropRole, PropSlot, RoomKind,
    furnishing::{activity::ActivityRole, domestic::DomesticRole},
};

/// Hard primitive cap per furniture item so real-time IPC/OGC evaluation stays bounded.
pub const MAX_FURN_OBSTACLES: usize = 8;

/// Supported furniture affordance archetypes.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum FurnKind {
    Chair,
    DiningChair,
    Bench,
    CafeTable,
    Barstool,
    Counter,
    Desk,
    Bed,
    Piano,
    TransitSeat,
    Armchair,
    Sofa,
}

/// Analytic signed-distance obstacle primitive in world-aligned metre space.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FurnPrimitive {
    Capsule {
        a: [f32; 3],
        b: [f32; 3],
        radius: f32,
    },
    Cylinder {
        center_xz: [f32; 2],
        y_min: f32,
        y_max: f32,
        radius: f32,
    },
    TorusRing {
        center: [f32; 3],
        major_r: f32,
        minor_r: f32,
    },
}

/// Ergonomic chair slide-rail descriptor for pull-back before sitting and tuck-in after sitting.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlideRail {
    pub axis_local: [f32; 3],
    pub pull_back_m: f32,
    pub tuck_forward_m: f32,
}

/// Complete analytic SDF + ergonomic interaction affordance for a single furniture fixture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FurnAffordanceSDF {
    pub kind: FurnKind,
    /// Height above floor datum in metres for seatable surfaces (`0.0` for non-seatable worktops).
    pub seat_surface_y: f32,
    /// Analytic obstacle primitives (`obstacles.len() <= 8`).
    pub obstacles: Vec<FurnPrimitive>,
    pub slide_rail: Option<SlideRail>,
    pub hand_grips: [[f32; 3]; 2],
    pub gaze_focus: [f32; 3],
}

impl FurnAffordanceSDF {
    /// Construct an affordance positioned at `origin` (`[x, floor_y, z]`) and rotated by `facing`.
    pub fn for_kind(kind: FurnKind, origin: [f32; 3], facing: u8) -> Self {
        let dir = facing % 4;
        let xform = |p: [f32; 3]| add3(origin, rotate_y_quarter(p, dir));
        let fwd = rotate_y_quarter([0.0, 0.0, 1.0], dir);
        let back_axis = [-fwd[0], 0.0, -fwd[2]];

        let mut sdf = match kind {
            FurnKind::Chair => {
                let seat_y = 0.455_f32;
                let mut obs = Vec::with_capacity(8);
                // 4 splayed legs (42, 138, 222, 318 deg around Y)
                for ang_deg in [42.0_f32, 138.0, 222.0, 318.0] {
                    let (s, c) = ang_deg.to_radians().sin_cos();
                    obs.push(FurnPrimitive::Capsule {
                        a: xform([0.172 * c, seat_y - 0.015, 0.172 * s]),
                        b: xform([0.215 * c, 0.0, 0.215 * s]),
                        radius: 0.019,
                    });
                }
                // Lower circular stretcher ring
                obs.push(FurnPrimitive::TorusRing {
                    center: xform([0.0, 0.19, 0.0]),
                    major_r: 0.186,
                    minor_r: 0.014,
                });
                // Molded seat pad
                let c_pad = xform([0.0, seat_y, 0.0]);
                obs.push(FurnPrimitive::Cylinder {
                    center_xz: [c_pad[0], c_pad[2]],
                    y_min: origin[1] + seat_y - 0.028,
                    y_max: origin[1] + seat_y + 0.004,
                    radius: 0.220,
                });
                // Arched backrest hoop (2 capsules covering left & right arches to apex)
                let hoop_l = xform([-0.185, seat_y, -0.185]);
                let hoop_top = xform([0.0, seat_y + 0.415, -0.240]);
                let hoop_r = xform([0.185, seat_y, -0.185]);
                obs.push(FurnPrimitive::Capsule {
                    a: hoop_l,
                    b: hoop_top,
                    radius: 0.018,
                });
                obs.push(FurnPrimitive::Capsule {
                    a: hoop_top,
                    b: hoop_r,
                    radius: 0.018,
                });

                Self {
                    kind,
                    seat_surface_y: seat_y,
                    obstacles: obs,
                    slide_rail: Some(SlideRail {
                        axis_local: back_axis,
                        pull_back_m: 0.165,
                        tuck_forward_m: 0.095,
                    }),
                    hand_grips: [
                        xform([-0.14, seat_y + 0.37, -0.22]),
                        xform([0.14, seat_y + 0.37, -0.22]),
                    ],
                    gaze_focus: xform([0.0, 0.78, 0.55]),
                }
            }
            FurnKind::DiningChair => {
                let seat_y = 0.455_f32;
                let mut obs = Vec::with_capacity(8);
                for (lx, lz) in [
                    (-0.185_f32, 0.185_f32),
                    (0.185, 0.185),
                    (-0.185, -0.195),
                    (0.185, -0.195),
                ] {
                    obs.push(FurnPrimitive::Capsule {
                        a: xform([lx * 0.92, seat_y - 0.015, lz * 0.92]),
                        b: xform([lx, 0.0, lz]),
                        radius: 0.018,
                    });
                }
                obs.push(FurnPrimitive::TorusRing {
                    center: xform([0.0, 0.19, 0.0]),
                    major_r: 0.182,
                    minor_r: 0.013,
                });
                let c_pad = xform([0.0, seat_y, 0.0]);
                obs.push(FurnPrimitive::Cylinder {
                    center_xz: [c_pad[0], c_pad[2]],
                    y_min: origin[1] + seat_y - 0.030,
                    y_max: origin[1] + seat_y + 0.004,
                    radius: 0.215,
                });
                obs.push(FurnPrimitive::Capsule {
                    a: xform([-0.175, seat_y, -0.195]),
                    b: xform([0.0, seat_y + 0.425, -0.225]),
                    radius: 0.018,
                });
                obs.push(FurnPrimitive::Capsule {
                    a: xform([0.0, seat_y + 0.425, -0.225]),
                    b: xform([0.175, seat_y, -0.195]),
                    radius: 0.018,
                });

                Self {
                    kind,
                    seat_surface_y: seat_y,
                    obstacles: obs,
                    slide_rail: Some(SlideRail {
                        axis_local: back_axis,
                        pull_back_m: 0.165,
                        tuck_forward_m: 0.095,
                    }),
                    hand_grips: [
                        xform([-0.14, seat_y + 0.39, -0.21]),
                        xform([0.14, seat_y + 0.39, -0.21]),
                    ],
                    gaze_focus: xform([0.0, 0.76, 0.58]),
                }
            }
            FurnKind::Bench => {
                let seat_y = 0.450_f32;
                let obs = vec![
                    FurnPrimitive::Capsule {
                        a: xform([-0.42, 0.0, 0.16]),
                        b: xform([-0.42, seat_y - 0.02, 0.16]),
                        radius: 0.024,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([0.42, 0.0, 0.16]),
                        b: xform([0.42, seat_y - 0.02, 0.16]),
                        radius: 0.024,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.42, 0.0, -0.18]),
                        b: xform([-0.42, 0.82, -0.20]),
                        radius: 0.024,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([0.42, 0.0, -0.18]),
                        b: xform([0.42, 0.82, -0.20]),
                        radius: 0.024,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, seat_y - 0.04, 0.10]),
                        b: xform([0.44, seat_y - 0.04, 0.10]),
                        radius: 0.045,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, seat_y - 0.04, -0.10]),
                        b: xform([0.44, seat_y - 0.04, -0.10]),
                        radius: 0.045,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, 0.78, -0.20]),
                        b: xform([0.44, 0.78, -0.20]),
                        radius: 0.036,
                    },
                ];
                Self {
                    kind,
                    seat_surface_y: seat_y,
                    obstacles: obs,
                    slide_rail: None,
                    hand_grips: [
                        xform([-0.36, seat_y + 0.02, 0.12]),
                        xform([0.36, seat_y + 0.02, 0.12]),
                    ],
                    gaze_focus: xform([0.0, 1.05, 1.10]),
                }
            }
            FurnKind::CafeTable => {
                let top_y = 0.745_f32;
                let c = xform([0.0, 0.0, 0.0]);
                let mut obs = Vec::with_capacity(5);
                obs.push(FurnPrimitive::Cylinder {
                    center_xz: [c[0], c[2]],
                    y_min: origin[1] + top_y - 0.165,
                    y_max: origin[1] + top_y + 0.010,
                    radius: 0.448,
                });
                obs.push(FurnPrimitive::Cylinder {
                    center_xz: [c[0], c[2]],
                    y_min: origin[1],
                    y_max: origin[1] + top_y - 0.030,
                    radius: 0.052,
                });
                for k in 0..3 {
                    let ang = (k as f32 * 120.0 + 30.0).to_radians();
                    let (s, cs) = ang.sin_cos();
                    obs.push(FurnPrimitive::Capsule {
                        a: xform([0.0, 0.024, 0.0]),
                        b: xform([0.36 * cs, 0.024, 0.36 * s]),
                        radius: 0.032,
                    });
                }
                Self {
                    kind,
                    seat_surface_y: 0.0,
                    obstacles: obs,
                    slide_rail: None,
                    hand_grips: [
                        xform([-0.22, top_y + 0.01, -0.32]),
                        xform([0.22, top_y + 0.01, -0.32]),
                    ],
                    gaze_focus: xform([0.0, top_y + 0.02, 0.0]),
                }
            }
            FurnKind::Barstool => {
                let seat_y = 0.720_f32;
                let mut obs = Vec::with_capacity(6);
                for ang_deg in [45.0_f32, 135.0, 225.0, 315.0] {
                    let (s, c) = ang_deg.to_radians().sin_cos();
                    obs.push(FurnPrimitive::Capsule {
                        a: xform([0.145 * c, seat_y - 0.02, 0.145 * s]),
                        b: xform([0.205 * c, 0.0, 0.205 * s]),
                        radius: 0.017,
                    });
                }
                obs.push(FurnPrimitive::TorusRing {
                    center: xform([0.0, 0.28, 0.0]),
                    major_r: 0.175,
                    minor_r: 0.013,
                });
                let c_pad = xform([0.0, seat_y, 0.0]);
                obs.push(FurnPrimitive::Cylinder {
                    center_xz: [c_pad[0], c_pad[2]],
                    y_min: origin[1] + seat_y - 0.035,
                    y_max: origin[1] + seat_y,
                    radius: 0.185,
                });
                Self {
                    kind,
                    seat_surface_y: seat_y,
                    obstacles: obs,
                    slide_rail: Some(SlideRail {
                        axis_local: back_axis,
                        pull_back_m: 0.140,
                        tuck_forward_m: 0.080,
                    }),
                    hand_grips: [
                        xform([-0.16, seat_y - 0.01, 0.0]),
                        xform([0.16, seat_y - 0.01, 0.0]),
                    ],
                    gaze_focus: xform([0.0, 1.05, 0.55]),
                }
            }
            FurnKind::Counter => {
                let c = xform([0.0, 0.0, 0.0]);
                let obs = vec![
                    FurnPrimitive::Cylinder {
                        center_xz: [c[0], c[2]],
                        y_min: origin[1],
                        y_max: origin[1] + 0.88,
                        radius: 0.42,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, 0.88, 0.28]),
                        b: xform([0.44, 0.88, 0.28]),
                        radius: 0.045,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, 0.88, -0.28]),
                        b: xform([0.44, 0.88, -0.28]),
                        radius: 0.045,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.42, 0.06, 0.34]),
                        b: xform([0.42, 0.06, 0.34]),
                        radius: 0.040,
                    },
                ];
                Self {
                    kind,
                    seat_surface_y: 0.0,
                    obstacles: obs,
                    slide_rail: None,
                    hand_grips: [xform([-0.24, 0.90, 0.28]), xform([0.24, 0.90, 0.28])],
                    gaze_focus: xform([0.0, 0.92, 0.0]),
                }
            }
            FurnKind::Desk => {
                let top_y = 0.740_f32;
                let obs = vec![
                    FurnPrimitive::Capsule {
                        a: xform([-0.40, 0.0, 0.26]),
                        b: xform([-0.40, top_y - 0.02, 0.26]),
                        radius: 0.022,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([0.40, 0.0, 0.26]),
                        b: xform([0.40, top_y - 0.02, 0.26]),
                        radius: 0.022,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.40, 0.0, -0.26]),
                        b: xform([-0.40, top_y - 0.02, -0.26]),
                        radius: 0.022,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([0.40, 0.0, -0.26]),
                        b: xform([0.40, top_y - 0.02, -0.26]),
                        radius: 0.022,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.42, top_y - 0.03, 0.14]),
                        b: xform([0.42, top_y - 0.03, 0.14]),
                        radius: 0.115,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.42, top_y - 0.03, -0.14]),
                        b: xform([0.42, top_y - 0.03, -0.14]),
                        radius: 0.115,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.38, 0.56, -0.25]),
                        b: xform([0.38, 0.56, -0.25]),
                        radius: 0.030,
                    },
                ];
                Self {
                    kind,
                    seat_surface_y: 0.0,
                    obstacles: obs,
                    slide_rail: None,
                    hand_grips: [
                        xform([-0.22, top_y + 0.01, 0.24]),
                        xform([0.22, top_y + 0.01, 0.24]),
                    ],
                    gaze_focus: xform([0.0, 0.95, -0.10]),
                }
            }
            FurnKind::Bed => {
                let mattress_y = 0.540_f32;
                let obs = vec![
                    FurnPrimitive::Capsule {
                        a: xform([-0.42, 0.0, -0.44]),
                        b: xform([-0.42, 0.50, -0.44]),
                        radius: 0.030,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([0.42, 0.0, -0.44]),
                        b: xform([0.42, 0.50, -0.44]),
                        radius: 0.030,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.42, 0.0, 0.44]),
                        b: xform([-0.42, 0.50, 0.44]),
                        radius: 0.030,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([0.42, 0.0, 0.44]),
                        b: xform([0.42, 0.50, 0.44]),
                        radius: 0.030,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.22, 0.40, -0.36]),
                        b: xform([-0.22, 0.40, 0.36]),
                        radius: 0.180,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([0.22, 0.40, -0.36]),
                        b: xform([0.22, 0.40, 0.36]),
                        radius: 0.180,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.42, 0.88, -0.44]),
                        b: xform([0.42, 0.88, -0.44]),
                        radius: 0.042,
                    },
                ];
                Self {
                    kind,
                    seat_surface_y: mattress_y,
                    obstacles: obs,
                    slide_rail: None,
                    hand_grips: [
                        xform([-0.42, mattress_y, 0.10]),
                        xform([0.42, mattress_y, 0.10]),
                    ],
                    gaze_focus: xform([0.0, 0.85, 0.60]),
                }
            }
            FurnKind::Piano => {
                let obs = vec![
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, 0.12, -0.04]),
                        b: xform([-0.44, 1.02, -0.04]),
                        radius: 0.155,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([0.44, 0.12, -0.04]),
                        b: xform([0.44, 1.02, -0.04]),
                        radius: 0.155,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, 0.72, 0.22]),
                        b: xform([0.44, 0.72, 0.22]),
                        radius: 0.065,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.42, 0.94, -0.10]),
                        b: xform([0.42, 0.94, -0.10]),
                        radius: 0.150,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.25, 0.08, 0.12]),
                        b: xform([0.25, 0.08, 0.12]),
                        radius: 0.050,
                    },
                ];
                Self {
                    kind,
                    seat_surface_y: 0.0,
                    obstacles: obs,
                    slide_rail: None,
                    hand_grips: [xform([-0.22, 0.74, 0.24]), xform([0.22, 0.74, 0.24])],
                    gaze_focus: xform([0.0, 1.05, 0.08]),
                }
            }
            FurnKind::TransitSeat => {
                let seat_y = 0.450_f32;
                let obs = vec![
                    FurnPrimitive::Capsule {
                        a: xform([-0.32, 0.0, 0.0]),
                        b: xform([-0.32, seat_y - 0.02, 0.0]),
                        radius: 0.032,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([0.32, 0.0, 0.0]),
                        b: xform([0.32, seat_y - 0.02, 0.0]),
                        radius: 0.032,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.38, seat_y - 0.03, 0.04]),
                        b: xform([0.38, seat_y - 0.03, 0.04]),
                        radius: 0.090,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.38, 0.76, -0.18]),
                        b: xform([0.38, 0.76, -0.18]),
                        radius: 0.060,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.40, 0.62, -0.10]),
                        b: xform([-0.40, 0.62, 0.16]),
                        radius: 0.022,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([0.40, 0.62, -0.10]),
                        b: xform([0.40, 0.62, 0.16]),
                        radius: 0.022,
                    },
                ];
                Self {
                    kind,
                    seat_surface_y: seat_y,
                    obstacles: obs,
                    slide_rail: None,
                    hand_grips: [xform([-0.40, 0.62, 0.08]), xform([0.40, 0.62, 0.08])],
                    gaze_focus: xform([0.0, 1.15, 1.50]),
                }
            }
            FurnKind::Armchair => {
                let seat_y = 0.430_f32;
                let c_pad = xform([0.0, seat_y, 0.02]);
                let obs = vec![
                    FurnPrimitive::Cylinder {
                        center_xz: [c_pad[0], c_pad[2]],
                        y_min: origin[1] + 0.14,
                        y_max: origin[1] + seat_y,
                        radius: 0.295,
                    },
                    // Left & right ±0.44 m upholstered side-armrest rolls + lower side panels
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, 0.58, -0.28]),
                        b: xform([-0.44, 0.58, 0.28]),
                        radius: 0.095,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([0.44, 0.58, -0.28]),
                        b: xform([0.44, 0.58, 0.28]),
                        radius: 0.095,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, 0.24, -0.26]),
                        b: xform([-0.44, 0.24, 0.26]),
                        radius: 0.090,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([0.44, 0.24, -0.26]),
                        b: xform([0.44, 0.24, 0.26]),
                        radius: 0.090,
                    },
                    // Upholstered lower + upper backrest capsules
                    FurnPrimitive::Capsule {
                        a: xform([-0.38, 0.56, -0.28]),
                        b: xform([0.38, 0.56, -0.28]),
                        radius: 0.105,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.40, 0.82, -0.32]),
                        b: xform([0.40, 0.82, -0.32]),
                        radius: 0.100,
                    },
                ];
                Self {
                    kind,
                    seat_surface_y: seat_y,
                    obstacles: obs,
                    slide_rail: None,
                    hand_grips: [xform([-0.42, 0.62, 0.10]), xform([0.42, 0.62, 0.10])],
                    gaze_focus: xform([0.0, 0.98, 1.25]),
                }
            }
            FurnKind::Sofa => {
                let seat_y = 0.430_f32;
                let c_pad = xform([0.0, seat_y, 0.03]);
                let obs = vec![
                    FurnPrimitive::Cylinder {
                        center_xz: [c_pad[0], c_pad[2]],
                        y_min: origin[1] + 0.12,
                        y_max: origin[1] + seat_y,
                        radius: 0.320,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, 0.26, 0.18]),
                        b: xform([0.44, 0.26, 0.18]),
                        radius: 0.135,
                    },
                    // Left & right ±0.44 m upholstered sofa armrests
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, 0.56, -0.28]),
                        b: xform([-0.44, 0.56, 0.28]),
                        radius: 0.105,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([0.44, 0.56, -0.28]),
                        b: xform([0.44, 0.56, 0.28]),
                        radius: 0.105,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, 0.22, -0.22]),
                        b: xform([0.44, 0.22, -0.22]),
                        radius: 0.120,
                    },
                    // Upholstered lower + upper backrest capsules
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, 0.58, -0.28]),
                        b: xform([0.44, 0.58, -0.28]),
                        radius: 0.110,
                    },
                    FurnPrimitive::Capsule {
                        a: xform([-0.44, 0.81, -0.31]),
                        b: xform([0.44, 0.81, -0.31]),
                        radius: 0.105,
                    },
                ];
                Self {
                    kind,
                    seat_surface_y: seat_y,
                    obstacles: obs,
                    slide_rail: None,
                    hand_grips: [xform([-0.42, 0.60, 0.12]), xform([0.42, 0.60, 0.12])],
                    gaze_focus: xform([0.0, 0.98, 1.45]),
                }
            }
        };

        debug_assert!(sdf.obstacles.len() <= MAX_FURN_OBSTACLES);
        sdf.obstacles.truncate(MAX_FURN_OBSTACLES);
        sdf
    }

    /// Translate every world-space primitive, hand grip, and gaze target by `offset`.
    #[must_use]
    pub fn translated(mut self, offset: [f32; 3]) -> Self {
        for prim in &mut self.obstacles {
            match prim {
                FurnPrimitive::Capsule { a, b, .. } => {
                    *a = add3(*a, offset);
                    *b = add3(*b, offset);
                }
                FurnPrimitive::Cylinder {
                    center_xz,
                    y_min,
                    y_max,
                    ..
                } => {
                    center_xz[0] += offset[0];
                    center_xz[1] += offset[2];
                    *y_min += offset[1];
                    *y_max += offset[1];
                }
                FurnPrimitive::TorusRing { center, .. } => {
                    *center = add3(*center, offset);
                }
            }
        }
        self.hand_grips[0] = add3(self.hand_grips[0], offset);
        self.hand_grips[1] = add3(self.hand_grips[1], offset);
        self.gaze_focus = add3(self.gaze_focus, offset);
        self
    }

    /// Verify invariant bounds (`obstacles.len() <= 8`, finite values, positive radii).
    pub fn is_valid(&self) -> bool {
        if self.obstacles.is_empty() || self.obstacles.len() > MAX_FURN_OBSTACLES {
            return false;
        }
        if !self.seat_surface_y.is_finite()
            || self.seat_surface_y < 0.0
            || !self.gaze_focus.iter().all(|v| v.is_finite())
            || !self.hand_grips.iter().flatten().all(|v| v.is_finite())
        {
            return false;
        }
        if let Some(rail) = self.slide_rail {
            let len_sq = rail.axis_local[0] * rail.axis_local[0]
                + rail.axis_local[1] * rail.axis_local[1]
                + rail.axis_local[2] * rail.axis_local[2];
            if !len_sq.is_finite()
                || len_sq < 0.5
                || !rail.pull_back_m.is_finite()
                || !rail.tuck_forward_m.is_finite()
                || rail.pull_back_m < 0.0
                || rail.tuck_forward_m < 0.0
            {
                return false;
            }
        }
        self.obstacles.iter().all(|prim| match *prim {
            FurnPrimitive::Capsule { a, b, radius } => {
                radius.is_finite()
                    && radius > 0.0
                    && a.iter().all(|v| v.is_finite())
                    && b.iter().all(|v| v.is_finite())
            }
            FurnPrimitive::Cylinder {
                center_xz,
                y_min,
                y_max,
                radius,
            } => {
                radius.is_finite()
                    && radius > 0.0
                    && center_xz.iter().all(|v| v.is_finite())
                    && y_min.is_finite()
                    && y_max.is_finite()
                    && y_max > y_min
            }
            FurnPrimitive::TorusRing {
                center,
                major_r,
                minor_r,
            } => {
                major_r.is_finite()
                    && minor_r.is_finite()
                    && major_r > 0.0
                    && minor_r > 0.0
                    && center.iter().all(|v| v.is_finite())
            }
        })
    }
}

/// Resolve the analytic zero-clip affordance SDF for a `PropSlot` within a `RoomKind`.
pub fn affordance_for_prop_slot(slot: PropSlot, room: RoomKind) -> Option<FurnAffordanceSDF> {
    let kind = match (slot.role, room) {
        (PropRole::Chair, RoomKind::Kitchen | RoomKind::Meeting) => FurnKind::DiningChair,
        (PropRole::Chair, RoomKind::Service) => FurnKind::Barstool,
        (PropRole::Chair, RoomKind::Circulation) => FurnKind::TransitSeat,
        (PropRole::Chair, _) => FurnKind::Chair,
        (PropRole::Table, RoomKind::Reading | RoomKind::Staff | RoomKind::Examination) => {
            FurnKind::Desk
        }
        (PropRole::Table, _) => FurnKind::CafeTable,
        (PropRole::Counter, _) => FurnKind::Counter,
        (PropRole::Cot, _) => FurnKind::Bed,
        (
            PropRole::Shelf
            | PropRole::Lamp
            | PropRole::TextileMachine
            | PropRole::WoodMachine
            | PropRole::FoodMachine
            | PropRole::MachineFrame
            | PropRole::DepositBox
            | PropRole::CinemaScreen
            | PropRole::BedFoot
            | PropRole::FilmProjector
            | PropRole::PottedFicus
            | PropRole::LitterBin
            | PropRole::MetalMachine,
            _,
        ) => return None,
    };
    let origin = [slot.point.x as f32, 0.0, slot.point.y as f32];
    Some(FurnAffordanceSDF::for_kind(kind, origin, slot.facing))
}

/// Resolve the analytic zero-clip affordance SDF for a domestic fixture role at `(point, facing)`.
pub fn affordance_for_domestic_role(
    role: DomesticRole,
    point: Point,
    facing: u8,
) -> Option<FurnAffordanceSDF> {
    let kind = match role {
        DomesticRole::Bed => FurnKind::Bed,
        DomesticRole::Vanity => FurnKind::Counter,
        DomesticRole::Toilet => FurnKind::Chair,
        DomesticRole::Nightstand => FurnKind::CafeTable,
        DomesticRole::Tub
        | DomesticRole::Shower
        | DomesticRole::ShowerScreen
        | DomesticRole::Mirror
        | DomesticRole::TowelRail
        | DomesticRole::PaperHolder
        | DomesticRole::BedroomPicture
        | DomesticRole::BedroomMirror => return None,
    };
    let origin = [point.x as f32, 0.0, point.y as f32];
    Some(FurnAffordanceSDF::for_kind(kind, origin, facing))
}

/// Resolve the analytic zero-clip affordance SDF for an upper-home [`ActivityRole`].
pub fn affordance_for_activity_role(
    role: ActivityRole,
    point: Point,
    facing: u8,
) -> Option<FurnAffordanceSDF> {
    let kind = match role {
        ActivityRole::ComputerDesk | ActivityRole::LampDesk => FurnKind::Desk,
        ActivityRole::DeskChair => FurnKind::Chair,
        ActivityRole::DiningTable => FurnKind::CafeTable,
        ActivityRole::DiningChair => FurnKind::DiningChair,
        ActivityRole::PianoLeft | ActivityRole::PianoRight => FurnKind::Piano,
        ActivityRole::FileCabinet | ActivityRole::Bookcase => return None,
    };
    let origin = [point.x as f32, 0.0, point.y as f32];
    Some(FurnAffordanceSDF::for_kind(kind, origin, facing))
}

/// Construct a transit bench / shelter seat affordance at `(point, facing)`.
pub fn affordance_for_transit_seat(point: Point, facing: u8) -> FurnAffordanceSDF {
    let origin = [point.x as f32, 0.0, point.y as f32];
    FurnAffordanceSDF::for_kind(FurnKind::TransitSeat, origin, facing)
}

/// Construct a wide-armrest lounge [`FurnKind::Armchair`] or [`FurnKind::Sofa`] affordance
/// for a living/parlor [`crate::furnishing::seating::SeatForm`] at `(point, facing)`.
pub fn affordance_for_seating_form(
    form: crate::furnishing::seating::SeatForm,
    point: Point,
    facing: u8,
) -> FurnAffordanceSDF {
    let kind = match form {
        crate::furnishing::seating::SeatForm::Sofa => FurnKind::Sofa,
        crate::furnishing::seating::SeatForm::Armchair
        | crate::furnishing::seating::SeatForm::PairedChairs => FurnKind::Armchair,
    };
    let origin = [point.x as f32, 0.0, point.y as f32];
    FurnAffordanceSDF::for_kind(kind, origin, facing)
}

#[inline]
fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Rotate local coordinates (`+Z` forward, `+X` right, `+Y` up) by `facing` clockwise quarter-turns
/// from `-Z` (`0 -> (0, -1)`, `1 -> (+1, 0)`, `2 -> (0, +1)`, `3 -> (-1, 0)`).
#[inline]
fn rotate_y_quarter(p: [f32; 3], facing: u8) -> [f32; 3] {
    match facing % 4 {
        0 => [-p[0], p[1], -p[2]],
        1 => [p[2], p[1], -p[0]],
        2 => [p[0], p[1], p[2]],
        _ => [-p[2], p[1], p[0]],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_twelve_furn_kinds_are_valid_and_bounded_by_eight_primitives() {
        let all_kinds = [
            FurnKind::Chair,
            FurnKind::DiningChair,
            FurnKind::Bench,
            FurnKind::CafeTable,
            FurnKind::Barstool,
            FurnKind::Counter,
            FurnKind::Desk,
            FurnKind::Bed,
            FurnKind::Piano,
            FurnKind::TransitSeat,
            FurnKind::Armchair,
            FurnKind::Sofa,
        ];
        for kind in all_kinds {
            for facing in 0..4 {
                let sdf = FurnAffordanceSDF::for_kind(kind, [2.0, 0.0, -3.0], facing);
                assert_eq!(sdf.kind, kind);
                assert!(
                    sdf.obstacles.len() <= MAX_FURN_OBSTACLES,
                    "{kind:?} exceeded 8 obstacles: {}",
                    sdf.obstacles.len()
                );
                assert!(sdf.is_valid(), "{kind:?} facing {facing} invalid: {sdf:?}");
            }
        }
    }

    #[test]
    fn armchair_and_sofa_cover_wide_side_armrests_and_backrest() {
        use crate::furnishing::seating::SeatForm;

        for (form, expected_kind) in [
            (SeatForm::Armchair, FurnKind::Armchair),
            (SeatForm::PairedChairs, FurnKind::Armchair),
            (SeatForm::Sofa, FurnKind::Sofa),
        ] {
            // facing = 2 keeps local (+X right, +Z forward) aligned with world (+X, +Z)
            let sdf = affordance_for_seating_form(form, Point::new(0, 0), 2);
            assert_eq!(sdf.kind, expected_kind);
            assert!(sdf.is_valid());
            assert!((sdf.seat_surface_y - 0.430).abs() < 1e-4);

            let mut has_left_arm = false;
            let mut has_right_arm = false;
            let mut has_tall_backrest = false;
            let mut has_seat_cylinder = false;
            for prim in &sdf.obstacles {
                match *prim {
                    FurnPrimitive::Cylinder { y_max, .. } => {
                        has_seat_cylinder = (y_max - sdf.seat_surface_y).abs() < 1e-4;
                    }
                    FurnPrimitive::Capsule { a, b, radius } => {
                        if a[0] <= -0.43 && b[0] <= -0.43 && (b[2] - a[2]).abs() >= 0.48 {
                            has_left_arm = true;
                        }
                        if a[0] >= 0.43 && b[0] >= 0.43 && (b[2] - a[2]).abs() >= 0.48 {
                            has_right_arm = true;
                        }
                        if a[2] <= -0.25 && b[2] <= -0.25 && a[1] + radius >= 0.90 {
                            has_tall_backrest = true;
                        }
                    }
                    FurnPrimitive::TorusRing { .. } => {}
                }
            }
            assert!(has_seat_cylinder, "{expected_kind:?} missing seat cylinder");
            assert!(
                has_left_arm && has_right_arm,
                "{expected_kind:?} missing ±0.44m side armrests: {sdf:?}"
            );
            assert!(
                has_tall_backrest,
                "{expected_kind:?} missing upper backrest capsule: {sdf:?}"
            );
        }
    }

    #[test]
    fn slide_rail_points_opposite_to_facing_direction() {
        // facing=0 means seated facing -Z; pull-back should move along +Z
        let chair_n = FurnAffordanceSDF::for_kind(FurnKind::Chair, [0.0, 0.0, 0.0], 0);
        let rail_n = chair_n.slide_rail.expect("chair has slide rail");
        assert!((rail_n.axis_local[0] - 0.0).abs() < 1e-6);
        assert!((rail_n.axis_local[2] - 1.0).abs() < 1e-6);
        assert!((rail_n.pull_back_m - 0.165).abs() < 1e-6);
        assert!((rail_n.tuck_forward_m - 0.095).abs() < 1e-6);

        // facing=1 means seated facing +X; pull-back should move along -X
        let chair_e = FurnAffordanceSDF::for_kind(FurnKind::DiningChair, [0.0, 0.0, 0.0], 1);
        let rail_e = chair_e.slide_rail.expect("dining chair has slide rail");
        assert!((rail_e.axis_local[0] - (-1.0)).abs() < 1e-6);
        assert!((rail_e.axis_local[2] - 0.0).abs() < 1e-6);
    }

    #[test]
    fn prop_slot_and_domestic_role_lookups_cover_expected_furniture() {
        let p = Point::new(4, -7);
        let dining = affordance_for_prop_slot(
            PropSlot {
                point: p,
                role: PropRole::Chair,
                facing: 2,
            },
            RoomKind::Kitchen,
        )
        .expect("kitchen chair");
        assert_eq!(dining.kind, FurnKind::DiningChair);
        assert!(dining.is_valid());

        let desk = affordance_for_prop_slot(
            PropSlot {
                point: p,
                role: PropRole::Table,
                facing: 1,
            },
            RoomKind::Reading,
        )
        .expect("reading desk");
        assert_eq!(desk.kind, FurnKind::Desk);
        assert!(desk.is_valid());

        let counter = affordance_for_prop_slot(
            PropSlot {
                point: p,
                role: PropRole::Counter,
                facing: 0,
            },
            RoomKind::Retail,
        )
        .expect("retail counter");
        assert_eq!(counter.kind, FurnKind::Counter);

        assert!(
            affordance_for_prop_slot(
                PropSlot {
                    point: p,
                    role: PropRole::LitterBin,
                    facing: 0,
                },
                RoomKind::Circulation,
            )
            .is_none()
        );

        let bed = affordance_for_domestic_role(DomesticRole::Bed, p, 3).expect("domestic bed");
        assert_eq!(bed.kind, FurnKind::Bed);
        assert!(bed.seat_surface_y > 0.4);
        assert!(bed.is_valid());
        assert!(affordance_for_domestic_role(DomesticRole::Mirror, p, 0).is_none());

        let piano =
            affordance_for_activity_role(ActivityRole::PianoLeft, p, 1).expect("upright piano");
        assert_eq!(piano.kind, FurnKind::Piano);
        assert!(piano.is_valid());

        let transit = affordance_for_transit_seat(p, 2);
        assert_eq!(transit.kind, FurnKind::TransitSeat);
        assert!(transit.is_valid());
    }
}
