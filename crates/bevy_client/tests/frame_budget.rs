//! Measure the live streaming schedule outside parallel content and audio tests.
use bevy::prelude::*;
use bevy_client::{
    Expedition, StreamingPlugin, configure_sim_sets, ensure_headless_primitives,
    headless_minimal_plugins,
};
use sandbox_world::Sandbox;
use std::time::Duration;

#[test]
fn headless_stream_view_frame_p95_stays_under_800us_budget() {
    let t0 = std::time::Instant::now();
    let mut app = App::new();
    app.add_plugins(headless_minimal_plugins());
    ensure_headless_primitives(&mut app);
    configure_sim_sets(&mut app);
    app.insert_resource(Expedition::test_instance(Sandbox::new(42)));
    app.add_plugins(StreamingPlugin);
    // Drain initial async spawn chunks until 12 consecutive ticks stay < 0.5 ms (up to 3 s).
    let warmup_deadline = std::time::Instant::now() + Duration::from_secs(3);
    let mut quiet_streak = 0usize;
    while std::time::Instant::now() < warmup_deadline && quiet_streak < 12 {
        let wt0 = std::time::Instant::now();
        app.update();
        if wt0.elapsed() < Duration::from_micros(500) {
            quiet_streak += 1;
        } else {
            quiet_streak = 0;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let cold_headless_s = t0.elapsed().as_secs_f64();

    let mut samples_us = Vec::with_capacity(80);
    for _ in 0..80 {
        let step_t0 = std::time::Instant::now();
        app.update();
        samples_us.push(step_t0.elapsed().as_secs_f64() * 1_000_000.0);
    }
    samples_us.sort_by(|a, b| a.total_cmp(b));
    let p50_ms = samples_us[samples_us.len() / 2] / 1_000.0;
    let p95_ms = samples_us[(samples_us.len() * 95) / 100] / 1_000.0;
    println!(
        "headless_cold_init_s={cold_headless_s:.3} stream_view_p50_ms={p50_ms:.4} stream_view_p95_ms={p95_ms:.4}"
    );
    assert!(
        p95_ms < 0.8,
        "steady-state stream_view p95 ({p95_ms:.4} ms) exceeded 0.8 ms budget"
    );
}
