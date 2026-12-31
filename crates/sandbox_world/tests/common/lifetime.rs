//! The calendar runs at its normal step. Visit intervals are in simulated
//! minutes and never control how often walking reversals are observed.
use sandbox_world::{
    Sandbox,
    households::CohortRepresentative,
    lifetime_track::{LifetimeTrackHarness, LifetimeTrackReport},
};

pub fn observe(
    label: &str,
    world: &mut Sandbox,
    cohort: &[CohortRepresentative],
    start: u16,
    days: usize,
    visit_every: Option<usize>,
) -> LifetimeTrackReport {
    assert!(cohort.len() >= 8, "{label} needs at least eight residents");
    let mut harness = LifetimeTrackHarness::new(cohort.to_vec());
    world.set_clock_minute_of_day(start);
    harness.observe_world(world);
    for minute in (0..days * 1440).step_by(15) {
        if let Some(period) = visit_every
            && minute.is_multiple_of(period)
        {
            let home = cohort[minute / period % cohort.len()].home;
            assert!(
                world.teleport_to_storey(home),
                "{label} could not visit {home:?}"
            );
        }
        harness.step_and_observe(world, 15);
    }
    let report = harness.build_report();
    assert_eq!(
        report.total_anomalies, 0,
        "{label} over {days} days {:#?}",
        report.anomalies
    );
    assert_eq!(
        report.residents.len(),
        cohort.len(),
        "{label} lost a resident"
    );
    for resident in &report.residents {
        assert!(
            resident.teleport_jumps == 0
                && resident.indoor_samples > 0
                && resident.distinct_tiles >= 12,
            "{label} {resident:?}"
        );
    }
    report
}
