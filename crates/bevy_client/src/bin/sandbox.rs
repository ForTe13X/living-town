//! Thin CLI entrypoint for the Survival Lab client binary.

use bevy::prelude::AppExit;
use bevy_client::{
    Options, USAGE, journey_metrics, missing_demos_feature_message, requested_demo_flag,
    run_sandbox,
};

#[global_allocator]
static ALLOCATOR: journey_metrics::TrackingAllocator = journey_metrics::TrackingAllocator;

fn main() -> AppExit {
    if matches!(std::env::args().nth(1).as_deref(), Some("-h" | "--help")) {
        println!("{USAGE}");
        return AppExit::Success;
    }

    #[cfg(not(feature = "demos"))]
    {
        let raw_args: Vec<String> = std::env::args().skip(1).collect();
        if let Some(flag) = requested_demo_flag(&raw_args) {
            eprintln!("{}", missing_demos_feature_message(flag));
            return AppExit::error();
        }
    }
    let _ = (missing_demos_feature_message, requested_demo_flag);

    let options = match Options::parse() {
        Ok(options) => options,
        Err(error) => {
            eprintln!("{error}\n{USAGE}");
            std::process::exit(2);
        }
    };

    run_sandbox(options)
}
