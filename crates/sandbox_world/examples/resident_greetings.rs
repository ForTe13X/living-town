//! Find meetings produced by ordinary floor simulation, retain a replayable observation.
use sandbox_world::Sandbox;
use serde_json::json;
use std::{collections::VecDeque, env, fs, path::PathBuf};
use worldgen::regional::SiteKind;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = PathBuf::from(env::args().nth(1).ok_or("output directory")?);
    fs::create_dir_all(&output)?;
    let mut rows = Vec::new();
    let mut selected = None;
    for seed in [42, 191, 97, 31122026] {
        let region = Sandbox::new_region(seed).ok_or("region")?;
        for kind in [
            SiteKind::Grocery,
            SiteKind::Hospital,
            SiteKind::Hotel,
            SiteKind::Home,
        ] {
            let Some(mut world) = region.fresh_site_visit(kind) else {
                continue;
            };
            let mut previous = VecDeque::new();
            let mut history = Vec::new();
            for _ in 0..360 {
                previous.push_back(world.to_json()?);
                if previous.len() > 4 {
                    previous.pop_front();
                }
                world.advance_inhabitants();
                let people = world.inhabitants();
                for resident in &people {
                    let Some(s) = resident.social.as_ref() else {
                        continue;
                    };
                    if s.last_greeting_tick != world.inhabitant_tick() || resident.id >= s.person_id
                    {
                        continue;
                    }
                    let other = people.iter().find(|p| p.id == s.person_id).unwrap();
                    assert!(
                        resident.is_greeting(world.inhabitant_tick())
                            && other.is_greeting(world.inhabitant_tick())
                    );
                    assert_eq!(resident.facing, (other.facing + 2) % 4);
                    let distance = world.player().x.abs_diff(resident.at.point.x)
                        + world.player().y.abs_diff(resident.at.point.y);
                    let row = json!({"tick":world.inhabitant_tick(),"distance":distance,"a":resident,"b":other});
                    if distance <= 8 && selected.is_none() {
                        let saved = previous.front().unwrap();
                        let mut replay = Sandbox::from_json(saved)?;
                        while replay.inhabitant_tick() < world.inhabitant_tick() {
                            replay.advance_inhabitants();
                        }
                        assert_eq!(replay.to_json()?, world.to_json()?);
                        fs::write(output.join("before-greeting.json"), saved)?;
                        selected = Some(
                            json!({"seed":seed,"site":kind.slug(),"meeting":row,"exact_replay":true}),
                        );
                    }
                    history.push(row);
                }
            }
            rows.push(json!({"seed":seed,"site":kind.slug(),"events":history}));
        }
    }
    if selected.is_none() {
        return Err("No face-to-face meeting witnessed near the player".into());
    }
    fs::write(
        output.join("greetings.json"),
        serde_json::to_vec_pretty(&json!({"captured":selected,"sites":rows}))?,
    )?;
    Ok(())
}
