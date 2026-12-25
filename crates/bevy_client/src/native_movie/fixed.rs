use super::*;
use bevy::time::TimeUpdateStrategy;

/// Number of initial post-warmup captured frames that keep two render-only settle updates
/// (`Settling(2)`) while opening scene meshes, materials, and UI layout passes stabilize.
/// Once initial warmup and scene/chunk readiness complete, `CaptureClock` switches to
/// `Settling(0)` (cutting steady-state fixed-capture cost from 4 `app.update()` ticks/frame
/// down to 2 while keeping fixed-step gameplay delta durations 100% bit-identical).
const INITIAL_FULL_SETTLE_CAPTURES: u8 = 4;

enum Phase {
    Warmup(u8),
    Next,
    Settling(u8),
    Pending(Instant),
    Draining(Instant),
}

pub(super) struct CaptureClock {
    phase: Phase,
    gameplay: bool,
    gameplay_frame: u32,
    upcoming_frame: u32,
    initial_settle_remaining: u8,
    scene_assets_settled: bool,
}

impl Default for CaptureClock {
    fn default() -> Self {
        Self {
            phase: Phase::Warmup(24),
            gameplay: false,
            gameplay_frame: 0,
            upcoming_frame: 0,
            initial_settle_remaining: INITIAL_FULL_SETTLE_CAPTURES,
            scene_assets_settled: true,
        }
    }
}

impl CaptureClock {
    pub(super) fn request_trace(&self) -> RequestTrace {
        RequestTrace::new(self.gameplay_frame, self.upcoming_frame)
    }

    fn set_scene_settled(&mut self, settled: bool) {
        self.scene_assets_settled = settled;
    }

    fn next_settle_ticks(&mut self) -> u8 {
        if self.initial_settle_remaining > 0 {
            self.initial_settle_remaining -= 1;
            2
        } else if !self.scene_assets_settled {
            1
        } else {
            0
        }
    }

    // Give initial opening frames two render-only updates (`Settling(2)`) to install newly
    // spawned meshes and UI, then switch to fast post-warmup capture (`Settling(0)`) once
    // scene/chunk assets have settled (`Settling(1)` while initial streaming is still active).
    fn begin(&mut self, finished: bool, step: Duration) -> Duration {
        self.gameplay = false;
        match self.phase {
            Phase::Warmup(ref mut n) => {
                self.gameplay = true;
                *n -= 1;
                if *n == 0 {
                    self.phase = Phase::Next;
                }
            }
            Phase::Next if finished => {
                self.phase = Phase::Draining(Instant::now());
                self.gameplay = true;
            }
            Phase::Next => {
                let settle = self.next_settle_ticks();
                self.phase = Phase::Settling(settle);
                self.gameplay = true;
                return step;
            }
            Phase::Draining(_) => self.gameplay = true,
            _ => {}
        }
        Duration::ZERO
    }
    pub(super) fn ready(&mut self) -> Result<bool, &'static str> {
        match self.phase {
            Phase::Settling(0) => {
                self.phase = Phase::Pending(Instant::now());
                Ok(true)
            }
            Phase::Settling(ref mut n) => {
                *n -= 1;
                Ok(false)
            }
            Phase::Pending(at) | Phase::Draining(at) if at.elapsed() > Duration::from_secs(30) => {
                Err("Timed out waiting for the fixed capture readback.")
            }
            _ => Ok(false),
        }
    }
    pub(super) fn acknowledge(&mut self) {
        self.phase = Phase::Next;
    }
}

pub(crate) fn advance(
    mut movie: ResMut<MovieCapture>,
    mut time: ResMut<TimeUpdateStrategy>,
    frame: Res<FrameCount>,
    expedition: Option<Res<crate::Expedition>>,
    visuals: Option<Res<crate::LaunchVisuals>>,
    view: Option<Res<crate::site_observation::Observation>>,
) {
    let step = movie.rate.step(movie.last_slot.map_or(0, |s| s + 1));
    let ring_settled = expedition
        .as_deref()
        .is_none_or(crate::streaming::initial_chunk_ring_settled);
    let scene_settled = movie.has_live_frame && ring_settled;
    let clock = movie.fixed.as_mut().expect("fixed capture schedule");
    clock.set_scene_settled(scene_settled);
    // Bevy increments the app counter in Last before extracting it for shaders.
    clock.upcoming_frame = frame.0.wrapping_add(1);
    if view.as_ref().is_some_and(|v| !v.render_ready()) {
        clock.gameplay = true;
        *time = TimeUpdateStrategy::ManualDuration(Duration::ZERO);
        return;
    }
    let duration = clock.begin(
        visuals.is_some_and(|v| v.demo_finished) || view.is_some_and(|v| v.finished()),
        step,
    );
    if !duration.is_zero() {
        clock.gameplay_frame = clock.upcoming_frame;
    }
    *time = TimeUpdateStrategy::ManualDuration(duration);
}

pub(crate) fn gameplay_step(movie: Option<Res<MovieCapture>>) -> bool {
    movie
        .as_deref()
        .and_then(|m| m.fixed.as_ref())
        .is_none_or(|clock| clock.gameplay)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirty_gameplay_instants_and_gpu_samples_cover_one_second() {
        let mut clock = CaptureClock {
            phase: Phase::Next,
            ..default()
        };
        let mut elapsed = Duration::ZERO;
        for slot in 0..30 {
            let dt = FrameRate::Fps30.step(slot);
            let advance = clock.begin(false, dt);
            assert!(!advance.is_zero() && clock.gameplay);
            elapsed += advance;
            assert_eq!(
                elapsed.as_nanos(),
                u128::from(slot + 1) * 1_000_000_000 / 30
            );
            while !clock.ready().unwrap() {
                assert_eq!(clock.begin(false, dt), Duration::ZERO);
                assert!(!clock.gameplay);
            }
            assert_eq!(clock.begin(false, dt), Duration::ZERO);
            clock.acknowledge();
        }
        assert_eq!(elapsed, Duration::from_secs(1));
    }

    #[test]
    fn another_gameplay_tick_requires_the_previous_gpu_frame() {
        let mut clock = CaptureClock {
            phase: Phase::Next,
            ..default()
        };
        let dt = FrameRate::Fps15.step(0);
        assert_eq!(clock.begin(false, dt), dt);
        assert!(clock.gameplay);
        assert!(!clock.ready().unwrap());
        assert_eq!(clock.begin(false, dt), Duration::ZERO);
        assert!(!clock.gameplay);
        assert!(!clock.ready().unwrap());
        assert_eq!(clock.begin(false, dt), Duration::ZERO);
        assert!(clock.ready().unwrap());
        for _ in 0..8 {
            assert_eq!(clock.begin(false, dt), Duration::ZERO);
            assert!(!clock.ready().unwrap());
            assert!(!clock.gameplay);
        }
        clock.acknowledge();
        assert_eq!(clock.begin(false, dt), dt);
        assert!(clock.gameplay);
    }

    #[test]
    fn post_warmup_fast_cadence_cuts_update_ticks_while_preserving_fixed_clock() {
        let mut clock = CaptureClock::default();
        let mut total_updates = 0usize;
        let mut gameplay_ticks = 0usize;
        let mut elapsed = Duration::ZERO;

        // Drain the 24 zero-dt warmup updates first.
        for _ in 0..24 {
            let adv = clock.begin(false, FrameRate::Fps30.step(0));
            assert_eq!(adv, Duration::ZERO);
            assert!(clock.gameplay);
            assert!(!clock.ready().expect("warmup ready check"));
            total_updates += 1;
        }

        // Simulate 60 captured slots (2.0 s @ 30 fps):
        // - slots 0..4: initial opening budget (`Settling(2)` -> 4 updates/slot including Pending delivery)
        // - slots 4..6: streaming not yet settled (`Settling(1)` -> 3 updates/slot)
        // - slots 6..60: settled steady state (`Settling(0)` -> 2 updates/slot: 1 gameplay+request + 1 readback delivery)
        for slot in 0..60u64 {
            clock.set_scene_settled(slot >= 6);
            let dt = FrameRate::Fps30.step(slot);

            let adv = clock.begin(false, dt);
            assert_eq!(adv, dt);
            assert!(clock.gameplay);
            gameplay_ticks += 1;
            elapsed += adv;
            total_updates += 1;

            let mut extra_settle_updates = 0usize;
            while !clock.ready().expect("settle ready check") {
                let settle_adv = clock.begin(false, dt);
                assert_eq!(settle_adv, Duration::ZERO);
                assert!(!clock.gameplay);
                extra_settle_updates += 1;
                total_updates += 1;
            }
            if slot < u64::from(INITIAL_FULL_SETTLE_CAPTURES) {
                assert_eq!(extra_settle_updates, 2, "slot {slot} should full-settle");
            } else if slot < 6 {
                assert_eq!(
                    extra_settle_updates, 1,
                    "slot {slot} should single-settle while streaming"
                );
            } else {
                assert_eq!(
                    extra_settle_updates, 0,
                    "settled post-warmup slot {slot} must request readback on the gameplay update"
                );
            }

            // Simulate the Pending readback-delivery update before acknowledging.
            assert_eq!(clock.begin(false, dt), Duration::ZERO);
            assert!(!clock.gameplay);
            total_updates += 1;
            clock.acknowledge();
        }

        assert_eq!(gameplay_ticks, 60);
        assert_eq!(elapsed, Duration::from_secs(2));
        // Old unconditionally-Settling(2) cost: 24 + 60 * 4 = 264 updates.
        // Fast post-warmup cost: 24 + 4 * 4 + 2 * 3 + 54 * 2 = 154 updates (steady-state 2 vs 4 = 2.0x reduction).
        assert_eq!(total_updates, 154);
    }
}
