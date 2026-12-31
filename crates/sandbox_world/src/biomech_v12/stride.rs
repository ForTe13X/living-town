//! Support and recovery in one stride. The terrain solver and the
//! rendered skeleton must sample the same foot at the same phase.

/// Full two-step cycle at the explorer's travelling pace (1.68 m/s).
pub const STRIDE: f32 = 1.42;
pub const SPRINT_STRIDE: f32 = 2.48;

/// Bound the resident's whole cycle once for the phase clock, foot
/// stations and terrain contacts, including short stair steps.
pub fn resident_cycle(metres: f32) -> f32 {
    if metres.is_finite() {
        metres.clamp(0.45, 2.40)
    } else {
        STRIDE
    }
}

/// Smoothed rise over horizontal distance. Steep treads use their own
/// geometry. Grade only redistributes stride on a continuous surface.
#[derive(Clone, Copy, Debug, Default)]
pub struct Grade(f32);

impl Grade {
    pub fn follow(&mut self, pitches: [f32; 2], dt: f32, stairs: bool) {
        if stairs {
            *self = Self::default();
            return;
        }
        if !dt.is_finite() || dt <= 0. {
            return;
        }
        let mean = (pitches[0] + pitches[1]) * 0.5;
        let slope = if mean.is_finite() {
            mean.clamp(-0.34, 0.34).tan()
        } else {
            0.
        };
        self.0 += (slope - self.0) * (1. - (-dt.clamp(0., 0.1) * 14.).exp());
    }

    /// Apply before accumulating distance so stance stays locked.
    pub fn stride_factor(self) -> f32 {
        1. - 0.50 * self.0.abs()
    }

    /// Bring the lower boot in under the pelvis and let the uphill
    /// knee bend. Scale the shift with leg length, not speed.
    pub fn offset(self, height_scale: f32) -> f32 {
        (0.40 * self.0 - 0.04 * self.0.abs()) * height_scale
    }

    pub fn trunk_pitch(self) -> f32 {
        (self.0 * 0.32).max(-0.04)
    }
}

// Keep the support distance continuous as stride length grows. Both
// feet touch briefly at a walk. At a run they leave the ground together.
pub fn support_fraction(run: f32) -> f32 {
    let run = run.clamp(0., 1.);
    let contact = 0.53 * STRIDE * (1. - run) + 0.28 * SPRINT_STRIDE * run;
    contact / (STRIDE * (1. - run) + SPRINT_STRIDE * run)
}

pub fn transfer(phase: f32, run: f32) -> f32 {
    let stance = support_fraction(run);
    ((phase - stance) / (1. - stance)).clamp(0., 1.)
}

/// The heel lands closer to the hip than the push-off point. With a
/// symmetric station the recovering knee hits full extension before
/// contact and pulls the pelvis down sharply on each step.
pub fn landing(stride: f32, run: f32) -> f32 {
    stride * support_fraction(run) * (0.42 + 0.02 * run.clamp(0., 1.))
}

pub fn forward(phase: f32, stride: f32, sprint_01: f32) -> f32 {
    let swing = transfer(phase, sprint_01);
    let reach = landing(stride, sprint_01);
    // Both ends of recovery match the planted foot's ground velocity.
    let recovery = swing * swing * (3. - 2. * swing)
        - (2.0 + 1.5 * sprint_01) * swing.powi(3) * (1. - swing).powi(2);
    reach + stride * (recovery - phase)
}

pub fn lift(phase: f32, sprint_01: f32, climbing_stairs: bool) -> f32 {
    let swing = transfer(phase, sprint_01);
    let lift = 0.103 + 0.17 * sprint_01 + if climbing_stairs { 0.085 } else { 0.0 };
    let arch = (std::f32::consts::PI * swing).sin().powi(2);
    // Load the lift early, then let the shin swing under the knee.
    let bias = 1.54 - 0.18 * sprint_01 - (1.18 - 0.46 * sprint_01) * swing;
    lift * arch * bias
}
