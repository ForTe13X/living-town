use super::*;
use bevy::time::TimeUpdateStrategy;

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
}

impl Default for CaptureClock {
    fn default() -> Self {
        Self {
            phase: Phase::Warmup(24),
            gameplay: false,
            gameplay_frame: 0,
            upcoming_frame: 0,
        }
    }
}

impl CaptureClock {
    pub(super) fn request_trace(&self) -> RequestTrace {
        RequestTrace::new(self.gameplay_frame, self.upcoming_frame)
    }

    // Give the offscreen target two render-only updates to install changed
    // meshes and UI before copying the result of this gameplay update.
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
                self.phase = Phase::Settling(2);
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
    visuals: Option<Res<crate::LaunchVisuals>>,
    view: Option<Res<crate::site_observation::Observation>>,
) {
    let step = movie.rate.step(movie.last_slot.map_or(0, |s| s + 1));
    let clock = movie.fixed.as_mut().expect("fixed capture schedule");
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
}
