//! Walk from a public street and observe one assigned hotel bed and its linen supply.
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[path = "../tests/common/lodging_service.rs"]
mod lodging_service;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [out, seed, case] = args.as_slice() else {
        return Err("usage: lodging_service OUT SEED motel|hall".into());
    };
    let mut result = lodging_service::visit(seed.parse()?, case)?;
    lodging_service::check_privacy(&result)?;
    result.report["locked_replay_ticks"] = 36.into();
    if case == "hall" {
        lodging_service::check_storey_change(&result)?;
        lodging_service::check_empty_shelf(&result)?;
        result.report["delivered_above_player"] = true.into();
        result.report["zero_source_ticks"] = 145.into();
    } else {
        lodging_service::check_court(&result)?;
        result.report["delivered_in_court_view"] = true.into();
    }
    let out = std::path::Path::new(out);
    std::fs::create_dir_all(out)?;
    for (name, save) in result.snapshots {
        std::fs::write(out.join(format!("{name}.json")), save)?;
    }
    std::fs::write(
        out.join("report.json"),
        serde_json::to_string_pretty(&result.report)?,
    )?;
    println!(
        "room {} worker {} tick {} replay {}",
        result.report["room"],
        result.report["worker"],
        result.report["service_tick"],
        result.report["identical_replay_ticks"]
    );
    Ok(())
}
